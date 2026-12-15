#[cfg(any(target_os = "linux", target_os = "macos"))]
pub fn limit_worker() -> Result<(), &'static str> {
    use rustix::process::{Resource, Rlimit, getrlimit, setrlimit};
    let lower = |resource, ceiling: u64| {
        let previous = getrlimit(resource);
        let bound = Some([previous.current, previous.maximum].into_iter().flatten().fold(ceiling, u64::min));
        setrlimit(resource, Rlimit { current: bound, maximum: bound }).map_err(|_| "Worker limit unavailable.")
    };
    lower(Resource::Core, 0)?;
    lower(Resource::Cpu, 4)?;
    lower(Resource::Fsize, 0)?;
    lower(Resource::Nofile, 32)?;
    #[cfg(target_os = "linux")]
    lower(Resource::As, 512 * 1024 * 1024)?;
    Ok(())
}

#[cfg(not(any(target_os = "linux", target_os = "macos")))]
pub fn limit_worker() -> Result<(), &'static str> {
    Err("This host has no supported worker limits.")
}
