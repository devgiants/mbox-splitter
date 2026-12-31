use crate::Result;
use std::{
    sync::{
        atomic::{AtomicBool, Ordering},
        mpsc, Arc, Mutex,
    },
    thread,
};

// Only the planner can assign indices. The queue holds at most one waiting
// range per copy thread, in addition to the ranges being published.
pub fn execute<J: Send>(
    workers: usize,
    plan: impl FnOnce(&mut dyn FnMut(J) -> Result<()>) -> Result<()>,
    mut publish: impl Fn(J) -> Result<()> + Sync,
) -> Result<()> {
    if workers == 1 {
        return plan(&mut publish);
    }
    let stopped = AtomicBool::new(false);
    thread::scope(|scope| {
        let (sender, receiver) = mpsc::sync_channel(workers - 1);
        let queue = Arc::new(Mutex::new(receiver));
        let mut handles = Vec::new();
        for _ in 1..workers {
            let queue = Arc::clone(&queue);
            let publish = &publish;
            let stopped = &stopped;
            handles.push(
                thread::Builder::new().spawn_scoped(scope, move || -> Result<()> {
                    loop {
                        // Release the receive lock before doing any file I/O.
                        let next = queue.lock().unwrap().recv();
                        let Ok(job) = next else { break };
                        if stopped.load(Ordering::Acquire) {
                            break;
                        }
                        let outcome =
                            std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| publish(job)))
                                .unwrap_or_else(|_| Err("copy worker panicked".into()));
                        if let Err(error) = outcome {
                            stopped.store(true, Ordering::Release);
                            return Err(error);
                        }
                    }
                    Ok(())
                })?,
            );
        }
        // Only consumers own receivers. Even if the queue fills, losing the
        // last worker wakes a blocked sender. Closing the sender wakes readers.
        drop(queue);
        let result = plan(&mut |job| {
            if stopped.load(Ordering::Acquire) {
                return Err("copy stopped".into());
            }
            sender.send(job).map_err(|_| "copy workers stopped".into())
        });
        if result.is_err() {
            stopped.store(true, Ordering::Release);
        }
        drop(sender);
        let mut failure = None;
        for handle in handles {
            let outcome = handle
                .join()
                .unwrap_or_else(|_| Err("copy worker panicked".into()));
            if let Err(error) = outcome {
                failure.get_or_insert(error);
            }
        }
        failure.map_or(result, Err)
    })
}
#[cfg(test)]
mod tests {
    use super::*;
    use std::{
        sync::{mpsc, Mutex},
        time::Duration,
    };

    const TIMEOUT: Duration = Duration::from_secs(5);
    #[test]
    fn ac_027_worker_panic_stops_new_submissions() {
        // The channel disconnects at thread exit, after panic handling.
        thread_local! {
            static UNTIL_EXIT: std::cell::OnceCell<mpsc::Sender<()>> = const { std::cell::OnceCell::new() };
        }
        let (signal, exited) = mpsc::channel();
        let result = execute(
            3,
            |send| {
                send(signal)?;
                assert_eq!(
                    exited.recv_timeout(TIMEOUT),
                    Err(mpsc::RecvTimeoutError::Disconnected)
                );
                assert!(send(mpsc::channel().0).is_err());
                Ok(())
            },
            |signal| {
                UNTIL_EXIT.with(|slot| slot.set(signal).unwrap());
                panic!("injected worker failure")
            },
        );
        assert_eq!(result.unwrap_err().to_string(), "copy worker panicked");
    }

    #[test]
    fn ac_025_one_worker_runs_inline() {
        let planner = std::thread::current().id();
        execute(
            1,
            |send| send(0),
            |_| {
                assert_eq!(std::thread::current().id(), planner);
                Ok(())
            },
        )
        .unwrap();
    }

    #[test]
    fn ac_025_planner_progresses_while_copies_are_held() {
        for workers in [2, 4] {
            let (started, wait) = mpsc::channel();
            let (release, gate) = mpsc::channel();
            let gate = Mutex::new(gate);
            execute(
                workers,
                |send| {
                    for i in 1..workers {
                        send(i)?;
                    }
                    let mut threads = std::collections::HashSet::new();
                    for _ in 1..workers {
                        threads.insert(wait.recv_timeout(TIMEOUT)?);
                    }
                    assert_eq!(threads.len(), workers - 1);
                    for _ in 1..workers {
                        release.send(())?;
                    }
                    Ok(())
                },
                |_| {
                    started.send(std::thread::current().id())?;
                    gate.lock().unwrap().recv_timeout(TIMEOUT)?;
                    Ok(())
                },
            )
            .unwrap();
        }
    }

    #[test]
    fn ac_027_planning_error_joins_active_copy() {
        let (started, wait) = mpsc::channel();
        let (release, gate) = mpsc::channel();
        let gate = Mutex::new(gate);
        let done = std::sync::atomic::AtomicBool::new(false);
        let result: Result<()> = execute(
            2,
            |send| {
                send(1)?;
                wait.recv_timeout(TIMEOUT)?;
                release.send(())?;
                Err("scan failed".into())
            },
            |_| {
                started.send(())?;
                gate.lock().unwrap().recv_timeout(TIMEOUT)?;
                done.store(true, std::sync::atomic::Ordering::SeqCst);
                Ok(())
            },
        );
        assert_eq!(result.unwrap_err().to_string(), "scan failed");
        assert!(done.into_inner());
    }

    #[test]
    fn ac_027_copy_failure_with_full_queue_releases_producer() {
        let (done, wait) = mpsc::channel();
        std::thread::spawn(move || {
            let (started, ready) = mpsc::channel();
            let (release, gate) = mpsc::channel();
            let gate = Mutex::new(gate);
            let result = execute(
                2,
                |send| {
                    send(0)?;
                    ready.recv_timeout(TIMEOUT)?;
                    send(1)?; // the only slot is occupied
                    release.send(())?;
                    for i in 2..100 {
                        send(i)?;
                    }
                    Ok(())
                },
                |_| {
                    started.send(())?;
                    gate.lock().unwrap().recv_timeout(TIMEOUT)?;
                    Err("copy failed".into())
                },
            );
            done.send(result).unwrap();
        });
        assert_eq!(
            wait.recv_timeout(TIMEOUT).unwrap().unwrap_err().to_string(),
            "copy failed"
        );
    }
}
