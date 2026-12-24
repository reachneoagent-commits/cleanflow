//! Cancelling looks. Only scans and lists register here, never anything that changes files.

use std::cell::RefCell;
use std::collections::HashMap;
use std::process::{Command, Output, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, LazyLock, Mutex};
use std::time::Duration;

#[derive(Default)]
pub struct Job {
    stopped: AtomicBool,
    pids: Mutex<Vec<u32>>,
}

/// The front end knows this word and stays quiet about it.
pub const CANCELLED: &str = "cancelled";

static JOBS: LazyLock<Mutex<HashMap<String, Arc<Job>>>> = LazyLock::new(Default::default);

thread_local! {
    static JOB: RefCell<Option<Arc<Job>>> = const { RefCell::new(None) };
}

fn current() -> Option<Arc<Job>> {
    JOB.with(|j| j.borrow().clone())
}

pub fn stopped() -> bool {
    JOB.with(|j| j.borrow().as_ref().is_some_and(|j| j.stopped.load(Ordering::SeqCst)))
}

pub fn start(task: &str) -> Arc<Job> {
    let job = Arc::new(Job::default());
    JOBS.lock().unwrap().insert(task.to_string(), job.clone());
    job
}

/// Runs `work` on this thread as `job`, so the programs it starts can be stopped.
pub fn run<T>(job: Arc<Job>, work: impl FnOnce() -> Result<T, String>) -> Result<T, String> {
    struct Clear;
    impl Drop for Clear {
        fn drop(&mut self) {
            JOB.with(|j| *j.borrow_mut() = None);
        }
    }
    JOB.with(|j| *j.borrow_mut() = Some(job));
    let _clear = Clear;
    let result = work();
    if stopped() { Err(CANCELLED.into()) } else { result }
}

/// Starts a program, noting it against the current job.
pub fn spawn(c: &mut Command) -> Result<(std::process::Child, Running), String> {
    let job = current();
    let Some(job) = job else {
        return Ok((c.spawn().map_err(|e| e.to_string())?, Running(None, 0)));
    };
    // Holding the list while starting means a cancel cannot slip in between.
    let mut pids = job.pids.lock().unwrap();
    if job.stopped.load(Ordering::SeqCst) {
        return Err(CANCELLED.into());
    }
    let child = c.spawn().map_err(|e| e.to_string())?;
    pids.push(child.id());
    drop(pids);
    let id = child.id();
    Ok((child, Running(Some(job), id)))
}

pub struct Running(Option<Arc<Job>>, u32);

impl Drop for Running {
    fn drop(&mut self) {
        if let Some(job) = &self.0 {
            job.pids.lock().unwrap().retain(|p| *p != self.1);
        }
    }
}

pub fn output(c: &mut Command) -> Result<Output, String> {
    let (child, _running) = spawn(c.stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::piped()))?;
    child.wait_with_output().map_err(|e| e.to_string())
}

/// `roots` and everything they started.
fn family(roots: &[u32]) -> Vec<u32> {
    let Ok(out) = Command::new("/bin/ps").args(["-Axo", "pid=,ppid="]).output() else { return roots.to_vec() };
    let pairs: Vec<(u32, u32)> = String::from_utf8_lossy(&out.stdout).lines().filter_map(|l| {
        let mut n = l.split_whitespace().map(str::parse);
        Some((n.next()?.ok()?, n.next()?.ok()?))
    }).collect();
    let mut all = roots.to_vec();
    let mut at = 0;
    while at < all.len() {
        let parent = all[at];
        all.extend(pairs.iter().filter(|(_, p)| *p == parent).map(|(c, _)| *c));
        at += 1;
    }
    all
}

fn signal(how: &str, pids: &[u32]) {
    if !pids.is_empty() {
        let _ = Command::new("/bin/kill").arg(how).args(pids.iter().map(u32::to_string)).output();
    }
}

pub fn stop(task: &str) {
    let Some(job) = JOBS.lock().unwrap().get(task).cloned() else { return };
    job.stopped.store(true, Ordering::SeqCst);
    let roots = job.pids.lock().unwrap().clone();
    if roots.is_empty() {
        return;
    }
    let found = family(&roots);
    signal("-TERM", &found);
    // Anything that ignores the polite request is ended a moment later.
    std::thread::spawn(move || {
        std::thread::sleep(Duration::from_secs(1));
        let mut left = family(&job.pids.lock().unwrap());
        left.extend(found.into_iter().skip(roots.len()));
        signal("-KILL", &left);
    });
}

/// Ends every look at once, for when the app quits.
pub fn stop_all() {
    let roots: Vec<u32> = JOBS.lock().unwrap().values().flat_map(|job| {
        job.stopped.store(true, Ordering::SeqCst);
        job.pids.lock().unwrap().clone()
    }).collect();
    if !roots.is_empty() {
        signal("-TERM", &family(&roots));
    }
}

#[tauri::command]
pub async fn cancel(task: String) {
    let _ = tauri::async_runtime::spawn_blocking(move || stop(&task)).await;
}

#[cfg(test)]
mod tests {
    #[test]
    fn cancelling_ends_the_program_and_what_it_started() {
        let job = super::start("test-cancel");
        let began = std::time::Instant::now();
        let worker = std::thread::spawn(move || super::run(job, || {
            let mut c = std::process::Command::new("/bin/sh");
            super::output(c.args(["-c", "sleep 30; echo done"])).map(drop)
        }));
        std::thread::sleep(std::time::Duration::from_millis(400));
        super::stop("test-cancel");
        assert_eq!(worker.join().unwrap(), Err(super::CANCELLED.to_string()));
        assert!(began.elapsed().as_secs() < 10);
    }
}
