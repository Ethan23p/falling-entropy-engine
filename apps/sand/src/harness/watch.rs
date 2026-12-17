//! The harness's watchdog: a run that stops making progress, or runs too long, says where it was
//! and exits instead of hanging silently. Every few seconds it also says on stderr which scene and
//! phase it's on, so a slow run reads as slow, not stuck.

use std::sync::Mutex;
use std::time::{Duration, Instant};

struct Progress {
    scene: &'static str,
    phase: u32,
    since: Instant,
}

static PROGRESS: Mutex<Option<Progress>> = Mutex::new(None);

/// `--stall` and `--limit`, in seconds.
pub fn limits(args: &[String]) -> Result<(Duration, Duration), String> {
    let (mut stall, mut limit) = (30.0, 600.0);
    let mut it = args.iter();
    while let Some(arg) = it.next() {
        let slot = match arg.as_str() {
            "--stall" => &mut stall,
            "--limit" => &mut limit,
            _ => continue,
        };
        let v = it.next().ok_or(format!("{arg} needs a value"))?;
        *slot = v.parse::<f64>().ok().filter(|s| *s > 0.0).ok_or(format!("bad {arg} `{v}`"))?;
    }
    Ok((Duration::from_secs_f64(stall), Duration::from_secs_f64(limit)))
}

/// Marks progress: `scene` has reached `phase`.
pub fn beat(scene: &'static str, phase: u32) {
    let mut p = PROGRESS.lock().unwrap_or_else(|e| e.into_inner());
    match p.as_mut() {
        Some(p) if p.scene == scene && p.phase == phase => {}
        _ => *p = Some(Progress { scene, phase, since: Instant::now() }),
    }
}

/// Where the run is, for messages.
pub fn now() -> String {
    now_of(&PROGRESS.lock().unwrap_or_else(|e| e.into_inner()))
}

/// Starts the watchdog thread.
pub fn start(stall: Duration, limit: Duration) {
    let began = Instant::now();
    std::thread::spawn(move || {
        let mut said = Instant::now();
        loop {
            std::thread::sleep(Duration::from_millis(250));
            let (stuck, at) = {
                let p = PROGRESS.lock().unwrap_or_else(|e| e.into_inner());
                (p.as_ref().map(|p| p.since.elapsed()).unwrap_or_default(), now_of(&p))
            };
            let total = began.elapsed();
            if stuck >= stall {
                eprintln!("strip: STALLED: {at} has made no progress for {:.1} s; stopping", stuck.as_secs_f64());
                std::process::exit(3);
            }
            if total >= limit {
                eprintln!("strip: OVER LIMIT: {:.0} s and still running ({at}); stopping", total.as_secs_f64());
                std::process::exit(3);
            }
            if said.elapsed() >= Duration::from_secs(5) {
                eprintln!("strip: {at} ({:.0} s in)", total.as_secs_f64());
                said = Instant::now();
            }
        }
    });
}

fn now_of(p: &Option<Progress>) -> String {
    match p {
        Some(p) => format!("{} at phase {}", p.scene, p.phase),
        None => "the run, before its first scene,".into(),
    }
}
