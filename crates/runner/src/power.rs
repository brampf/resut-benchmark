use crate::measurement::Observation;
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use std::{
    ffi::{CStr, c_void},
    io,
    ptr::null,
};

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) enum AssertionKind {
    Display,
    IdleSystem,
}

pub(crate) trait AssertionApi: Sync {
    fn create(&self, kind: AssertionKind) -> io::Result<u32>;
    fn release(&self, id: u32);
    fn system_display(&self) -> io::Result<bool>;
    fn active(&self, id: u32) -> io::Result<bool>;
}

struct Assertion<'a> {
    api: &'a dyn AssertionApi,
    id: u32,
}

impl Drop for Assertion<'_> {
    fn drop(&mut self) {
        self.api.release(self.id);
    }
}

pub(crate) struct RunPower<'a> {
    api: &'a dyn AssertionApi,
    display: io::Result<Assertion<'a>>,
    idle_system: io::Result<Assertion<'a>>,
}

impl<'a> RunPower<'a> {
    pub fn acquire(api: &'a dyn AssertionApi) -> Self {
        let acquire = |kind| api.create(kind).map(|id| Assertion { api, id });
        Self {
            api,
            display: acquire(AssertionKind::Display),
            idle_system: acquire(AssertionKind::IdleSystem),
        }
    }

    pub fn snapshot(&self) -> PowerSnapshot {
        let owned = |assertion: &io::Result<Assertion<'_>>| match assertion {
            Ok(assertion) => observed(self.api.active(assertion.id)),
            Err(error) => unavailable(error),
        };
        PowerSnapshot {
            system_display: observed(self.api.system_display()),
            runner_display: owned(&self.display),
            runner_idle_system: owned(&self.idle_system),
        }
    }
}

#[derive(Clone, Debug, Deserialize, Serialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub(crate) struct PowerSnapshot {
    system_display: Observation<bool>,
    runner_display: Observation<bool>,
    runner_idle_system: Observation<bool>,
}

impl PowerSnapshot {
    pub fn verified(&self) -> bool {
        [
            &self.system_display,
            &self.runner_display,
            &self.runner_idle_system,
        ]
        .into_iter()
        .all(|observation| matches!(observation, Observation::Measured { value: true }))
    }
}

fn observed(result: io::Result<bool>) -> Observation<bool> {
    match result {
        Ok(value) => Observation::Measured { value },
        Err(error) => unavailable(&error),
    }
}

fn unavailable(error: &io::Error) -> Observation<bool> {
    Observation::Unavailable {
        value: (),
        reason: error.to_string(),
    }
}

pub(crate) struct MacAssertions;

type CfRef = *const c_void;

#[link(name = "IOKit", kind = "framework")]
unsafe extern "C" {
    fn IOPMAssertionCreateWithName(kind: CfRef, level: u32, name: CfRef, id: *mut u32) -> i32;
    fn IOPMAssertionRelease(id: u32) -> i32;
    fn IOPMCopyAssertionsStatus(status: *mut CfRef) -> i32;
    fn IOPMAssertionCopyProperties(id: u32) -> CfRef;
}

#[link(name = "CoreFoundation", kind = "framework")]
unsafe extern "C" {
    fn CFStringCreateWithCString(
        allocator: CfRef,
        text: *const libc::c_char,
        encoding: u32,
    ) -> CfRef;
    fn CFDictionaryGetValue(dictionary: CfRef, key: CfRef) -> CfRef;
    fn CFGetTypeID(object: CfRef) -> libc::c_ulong;
    fn CFNumberGetTypeID() -> libc::c_ulong;
    fn CFNumberGetValue(number: CfRef, kind: libc::c_long, value: *mut c_void) -> u8;
    fn CFRelease(object: CfRef);
}

const DISPLAY: &CStr = c"PreventUserIdleDisplaySleep";
const IDLE_SYSTEM: &CStr = c"PreventUserIdleSystemSleep";
const ASSERTION_ON: u32 = 255;
const UTF8: u32 = 0x0800_0100;
const CF_NUMBER_INT: libc::c_long = 9;

impl AssertionApi for MacAssertions {
    fn create(&self, kind: AssertionKind) -> io::Result<u32> {
        let kind = match kind {
            AssertionKind::Display => DISPLAY,
            AssertionKind::IdleSystem => IDLE_SYSTEM,
        };
        let name = CfOwned::string(c"Resut Benchmark run")?;
        let cf_kind = CfOwned::string(kind)?;
        let mut id = 0;
        // SAFETY: both strings are live CFStrings and id is a writable assertion ID.
        let result =
            unsafe { IOPMAssertionCreateWithName(cf_kind.0, ASSERTION_ON, name.0, &mut id) };
        if result == 0 && id != 0 {
            Ok(id)
        } else {
            Err(io::Error::other(format!(
                "IOPMAssertionCreateWithName({kind:?}) returned {result:#x} with ID {id}"
            )))
        }
    }

    fn release(&self, id: u32) {
        // SAFETY: the guard releases exactly the ID returned to this process.
        unsafe { IOPMAssertionRelease(id) };
    }

    fn system_display(&self) -> io::Result<bool> {
        let mut status = null();
        // SAFETY: status is writable storage for the returned CFDictionary reference.
        let result = unsafe { IOPMCopyAssertionsStatus(&mut status) };
        if result != 0 {
            return Err(io::Error::other(format!(
                "IOPMCopyAssertionsStatus returned {result:#x}"
            )));
        }
        CfOwned::from_create(status, "IOPMCopyAssertionsStatus")?.assertion_on(DISPLAY)
    }

    fn active(&self, id: u32) -> io::Result<bool> {
        // SAFETY: the assertion ID was created in this process and is still guarded.
        let properties = unsafe { IOPMAssertionCopyProperties(id) };
        CfOwned::from_create(properties, "IOPMAssertionCopyProperties")?
            .assertion_on(c"AssertLevel")
    }
}

struct CfOwned(CfRef);

impl CfOwned {
    fn from_create(value: CfRef, operation: &str) -> io::Result<Self> {
        if value.is_null() {
            Err(io::Error::other(format!("{operation} returned no value")))
        } else {
            Ok(Self(value))
        }
    }

    fn string(text: &CStr) -> io::Result<Self> {
        // SAFETY: text is a live NUL-terminated string and NULL selects the default allocator.
        let value = unsafe { CFStringCreateWithCString(null(), text.as_ptr(), UTF8) };
        Self::from_create(value, "CFStringCreateWithCString")
    }

    fn assertion_on(&self, key: &CStr) -> io::Result<bool> {
        let cf_key = Self::string(key)?;
        let mut level = 0_i32;
        // SAFETY: callers hold an IOKit dictionary. The borrowed value must be
        // a CFNumber before conversion into the SDK's C int representation.
        let readable = unsafe {
            let value = CFDictionaryGetValue(self.0, cf_key.0);
            !value.is_null()
                && CFGetTypeID(value) == CFNumberGetTypeID()
                && CFNumberGetValue(value, CF_NUMBER_INT, (&mut level as *mut i32).cast()) != 0
        };
        if readable && level >= 0 {
            Ok(level > 0)
        } else {
            Err(io::Error::other(format!(
                "assertion level {key:?} was unavailable"
            )))
        }
    }
}

impl Drop for CfOwned {
    fn drop(&mut self) {
        // SAFETY: this wrapper owns one non-null Create/Copy reference.
        unsafe { CFRelease(self.0) }
    }
}
