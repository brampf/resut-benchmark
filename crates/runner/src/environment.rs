use crate::{
    bench_error::Result,
    record::Environment,
    suite::{hash, hash_file},
};
use std::{
    env,
    ffi::{CStr, c_void},
    io,
};

pub(crate) fn identity() -> Result<Environment> {
    let mut memory = [0; 8];
    if sysctl(c"hw.memsize", &mut memory)? != memory.len() {
        return Err(io::Error::other("unexpected hw.memsize length").into());
    }
    Ok(Environment {
        architecture: env::consts::ARCH.into(),
        os: env::consts::OS.into(),
        os_build: sysctl_string(c"kern.osversion")?,
        hardware_model: sysctl_string(c"hw.model")?,
        cpu: sysctl_string(c"machdep.cpu.brand_string")?,
        memory_bytes: u64::from_ne_bytes(memory),
        machine_sha256: machine_digest()?,
        runner_sha256: hash_file(&env::current_exe()?)?,
    })
}

fn sysctl_string(name: &CStr) -> io::Result<String> {
    let mut buffer = [0; 256];
    let length = sysctl(name, &mut buffer)?;
    let value = CStr::from_bytes_with_nul(&buffer[..length]).map_err(io::Error::other)?;
    value.to_str().map(str::to_owned).map_err(io::Error::other)
}

fn sysctl(name: &CStr, buffer: &mut [u8]) -> io::Result<usize> {
    let mut length = buffer.len();
    // SAFETY: name is NUL terminated, buffer is writable for length bytes,
    // and null/newlen=0 requests a read only.
    let result = unsafe {
        libc::sysctlbyname(
            name.as_ptr(),
            buffer.as_mut_ptr().cast::<c_void>(),
            &mut length,
            std::ptr::null_mut(),
            0,
        )
    };
    if result == -1 {
        return Err(io::Error::last_os_error());
    }
    if length > buffer.len() {
        return Err(io::Error::other("sysctl value exceeds its buffer"));
    }
    Ok(length)
}

fn machine_digest() -> io::Result<String> {
    unsafe extern "C" {
        // macOS SDK gethostuuid.h declares a 16-byte uuid_t output.
        fn gethostuuid(id: *mut u8, timeout: *const libc::timespec) -> libc::c_int;
    }
    let timeout = libc::timespec {
        tv_sec: 1,
        tv_nsec: 0,
    };
    let mut id = [0; 16];
    // SAFETY: the UUID buffer is valid for 16 bytes and timeout points to
    // an initialized timespec for the duration of the call.
    if unsafe { gethostuuid(id.as_mut_ptr(), &timeout) } == -1 {
        return Err(io::Error::last_os_error());
    }
    Ok(hash(&id))
}
