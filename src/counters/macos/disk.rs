//! Read each block driver's statistics once. sysinfo 0.40.5 reports them per
//! mounted volume, so two APFS volumes can refer to the same counter. A failed
//! sysinfo disk refresh can also leave zero or a stale value in `Disk::usage`.
//! https://github.com/apple-oss-distributions/IOStorageFamily/blob/main/IOBlockStorageDriver.h

use libc::{boolean_t, kern_return_t, mach_port_t, KERN_SUCCESS};
use std::collections::BTreeMap;
use std::ffi::{c_char, c_void, CStr};
use std::ptr;

type CfRef = *const c_void;

#[link(name = "IOKit", kind = "framework")]
unsafe extern "C" {
    fn IOServiceMatching(name: *const c_char) -> CfRef;
    fn IOServiceGetMatchingServices(
        port: mach_port_t,
        matching: CfRef,
        iter: *mut mach_port_t,
    ) -> kern_return_t;
    fn IOIteratorNext(iter: mach_port_t) -> mach_port_t;
    fn IOIteratorIsValid(iter: mach_port_t) -> boolean_t;
    fn IOObjectRelease(object: mach_port_t) -> kern_return_t;
    fn IORegistryEntryGetRegistryEntryID(entry: mach_port_t, id: *mut u64) -> kern_return_t;
    fn IORegistryEntrySearchCFProperty(
        entry: mach_port_t,
        plane: *const c_char,
        key: CfRef,
        allocator: CfRef,
        options: u32,
    ) -> CfRef;
}

#[link(name = "CoreFoundation", kind = "framework")]
unsafe extern "C" {
    fn CFStringCreateWithCString(allocator: CfRef, string: *const c_char, encoding: u32) -> CfRef;
    fn CFGetTypeID(value: CfRef) -> usize;
    fn CFDictionaryGetTypeID() -> usize;
    fn CFDictionaryGetValue(dict: CfRef, key: CfRef) -> CfRef;
    fn CFNumberGetTypeID() -> usize;
    fn CFNumberGetValue(number: CfRef, kind: isize, value: *mut c_void) -> u8;
    fn CFEqual(a: CfRef, b: CfRef) -> u8;
    fn CFRelease(value: CfRef);
}

struct IoObject(mach_port_t);

impl Drop for IoObject {
    fn drop(&mut self) {
        // SAFETY: one owned reference from GetMatchingServices or IteratorNext.
        unsafe { IOObjectRelease(self.0) };
    }
}

struct OwnedCf(CfRef);

impl OwnedCf {
    fn string(s: &CStr) -> Option<Self> {
        const UTF8: u32 = 0x0800_0100;
        // SAFETY: the string is NUL-terminated and copied by Core Foundation.
        let ptr = unsafe { CFStringCreateWithCString(ptr::null(), s.as_ptr(), UTF8) };
        (!ptr.is_null()).then(|| Self(ptr))
    }

    fn property(driver: &IoObject, key: &Self, options: u32) -> Option<Self> {
        // SAFETY: both driver and key stay alive through the call. Search returns
        // an owned reference, including when it finds a property on a parent.
        let ptr = unsafe {
            IORegistryEntrySearchCFProperty(
                driver.0,
                c"IOService".as_ptr(),
                key.0,
                ptr::null(),
                options,
            )
        };
        (!ptr.is_null()).then(|| Self(ptr))
    }

    fn value(&self, key: &Self) -> Option<CfRef> {
        // SAFETY: only dictionaries are queried. Values are borrowed until the
        // dictionary is released; callers use them while holding `self`.
        unsafe {
            if CFGetTypeID(self.0) != CFDictionaryGetTypeID() {
                return None;
            }
            let ptr = CFDictionaryGetValue(self.0, key.0);
            (!ptr.is_null()).then_some(ptr)
        }
    }
}

impl Drop for OwnedCf {
    fn drop(&mut self) {
        // SAFETY: only non-null owned references are wrapped.
        unsafe { CFRelease(self.0) };
    }
}

pub(super) fn drivers() -> Option<BTreeMap<u64, u64>> {
    const RECURSIVE_PARENTS: u32 = 1 | 2;
    const SINT64: isize = 4;
    let statistics = OwnedCf::string(c"Statistics")?;
    let writes = OwnedCf::string(c"Bytes (Write)")?;
    let protocol = OwnedCf::string(c"Protocol Characteristics")?;
    let interconnect = OwnedCf::string(c"Physical Interconnect")?;
    let virtual_interface = OwnedCf::string(c"Virtual Interface")?;
    let mut drives = BTreeMap::new();

    // SAFETY: the default port is zero. GetMatchingServices consumes the
    // matching dictionary even on failure. Every nonzero handle is owned.
    // https://github.com/apple-oss-distributions/IOKitUser/blob/main/IOKitLib.h
    unsafe {
        let matching = IOServiceMatching(c"IOBlockStorageDriver".as_ptr());
        let mut iter = 0;
        if matching.is_null()
            || IOServiceGetMatchingServices(0, matching, &mut iter) != KERN_SUCCESS
            || iter == 0
        {
            return None;
        }
        let iter = IoObject(iter);
        loop {
            let driver = IOIteratorNext(iter.0);
            if driver == 0 {
                break;
            }
            let driver = IoObject(driver);
            // Exclude file-backed disk images and RAM disks advertised as virtual.
            if let Some(props) = OwnedCf::property(&driver, &protocol, RECURSIVE_PARENTS) {
                if props
                    .value(&interconnect)
                    .is_some_and(|value| CFEqual(value, virtual_interface.0) != 0)
                {
                    continue;
                }
            }

            // Reject partial totals. The dictionary owns the borrowed CFNumber
            // and the output buffer is exactly the requested signed 64-bit type.
            let stats = OwnedCf::property(&driver, &statistics, 0)?;
            let value = stats.value(&writes)?;
            let mut bytes = 0i64;
            let mut id = 0;
            if CFGetTypeID(value) != CFNumberGetTypeID()
                || CFNumberGetValue(value, SINT64, ptr::addr_of_mut!(bytes).cast()) == 0
                || IORegistryEntryGetRegistryEntryID(driver.0, &mut id) != KERN_SUCCESS
            {
                return None;
            }
            drives.insert(id, u64::try_from(bytes).ok()?);
        }
        (IOIteratorIsValid(iter.0) != 0).then_some(drives)
    }
}
