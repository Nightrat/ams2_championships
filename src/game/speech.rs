//! How the spotter's calls are said: a queue that keeps only what is still worth saying, and a
//! speaker thread that hands it to the voice one line at a time.
//!
//! The voice is a persistent PowerShell process driving `System.Speech` (classic SAPI — always
//! there on Windows, no language packs needed). It speaks each line synchronously and answers
//! with a line of its own when done, so the queue — not the synthesizer — holds whatever is
//! waiting. That is what lets a stale call be dropped and an urgent one go first: handed to the
//! synthesizer up front, every line would be read out in order however late it came.

use std::collections::VecDeque;
use std::sync::{Arc, Condvar, Mutex};
use std::time::{Duration, Instant};

use crate::game::spotter::Call;
#[cfg(windows)]
use crate::game::spotter::Focus;

#[cfg(test)]
#[path = "../tests/game/speech.rs"]
mod tests;

/// What is waiting to be said. Plain data, so the choosing can be tested without a voice.
#[derive(Default)]
pub(crate) struct SpeechQueue {
    items: VecDeque<(Call, Instant)>,
}

impl SpeechQueue {
    /// Queues a call made at `now`. It replaces any call of the same kind still waiting: the
    /// newer one is the truth (two gap calls, a yellow then a green).
    pub(crate) fn push(&mut self, call: Call, now: Instant) {
        self.items.retain(|(c, _)| c.kind != call.kind);
        self.items.push_back((call, now));
    }

    /// The next call to say at `now`: the oldest urgent one, else the oldest. Calls older than
    /// their kind's [`max_age`](crate::game::spotter::CallKind::max_age) are dropped unsaid.
    pub(crate) fn pop(&mut self, now: Instant) -> Option<Call> {
        self.items
            .retain(|(c, at)| now.saturating_duration_since(*at) <= c.kind.max_age());
        let i = self
            .items
            .iter()
            .position(|(c, _)| c.urgent)
            .or_else(|| (!self.items.is_empty()).then_some(0))?;
        self.items.remove(i).map(|(c, _)| c)
    }

    pub(crate) fn clear(&mut self) {
        self.items.clear();
    }
}

/// The queue shared by the spotter thread, which fills it, and the speaker thread, which empties it.
#[derive(Clone, Default)]
pub struct Queue(Arc<(Mutex<SpeechQueue>, Condvar)>);

impl Queue {
    pub fn push_all(&self, calls: Vec<Call>, now: Instant) {
        if calls.is_empty() {
            return;
        }
        let (lock, wake) = &*self.0;
        let mut q = lock.lock().unwrap();
        for call in calls {
            q.push(call, now);
        }
        wake.notify_one();
    }

    pub fn clear(&self) {
        self.0 .0.lock().unwrap().clear();
    }

    /// The next call, waiting up to `timeout` for one.
    #[cfg_attr(not(windows), allow(dead_code))]
    fn wait_pop(&self, timeout: Duration) -> Option<Call> {
        let (lock, wake) = &*self.0;
        let mut q = lock.lock().unwrap();
        if let Some(c) = q.pop(Instant::now()) {
            return Some(c);
        }
        q = wake.wait_timeout(q, timeout).unwrap().0;
        q.pop(Instant::now())
    }
}

/// The speech process. Dropping it kills the process, so a line it is in the middle of stops,
/// and the child is reaped.
#[cfg(windows)]
struct Tts {
    child: std::process::Child,
    stdin: std::io::BufWriter<std::process::ChildStdin>,
    stdout: std::io::BufReader<std::process::ChildStdout>,
}

#[cfg(windows)]
impl Tts {
    /// Starts the voice and waits until it is ready to speak. A voice that is not installed
    /// falls back to the system default rather than silencing the spotter.
    fn spawn(voice: Option<&str>) -> Option<Tts> {
        use std::io::BufRead;
        use std::process::{Command, Stdio};
        let voice_cmd = match voice {
            Some(v) => format!("try{{$v.SelectVoice('{}')}}catch{{}};", v.replace('\'', "''")),
            None => String::new(),
        };
        // Lines are read as UTF-8 (driver names are not all ASCII), and each one is answered
        // once spoken; "ready" says the voice has loaded.
        let script = format!(
            "Add-Type -AssemblyName System.Speech;\
            $v=New-Object System.Speech.Synthesis.SpeechSynthesizer;\
            {voice_cmd}\
            $in=New-Object IO.StreamReader([Console]::OpenStandardInput(),(New-Object Text.UTF8Encoding $false));\
            [Console]::Out.WriteLine('ready');[Console]::Out.Flush();\
            while(($l=$in.ReadLine()) -ne $null){{\
              try{{$v.Speak($l)}}catch{{}};\
              [Console]::Out.WriteLine('.');[Console]::Out.Flush()\
            }}"
        );
        let mut child = Command::new("powershell")
            .args(["-NoProfile", "-NonInteractive", "-Command", &script])
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .spawn()
            .ok()?;
        let (Some(stdin), Some(stdout)) = (child.stdin.take(), child.stdout.take()) else {
            let _ = child.kill();
            let _ = child.wait();
            return None;
        };
        let mut tts = Tts {
            child,
            stdin: std::io::BufWriter::new(stdin),
            stdout: std::io::BufReader::new(stdout),
        };
        let mut ready = String::new();
        match tts.stdout.read_line(&mut ready) {
            Ok(n) if n > 0 && ready.trim() == "ready" => Some(tts),
            _ => None, // dropped: killed and reaped
        }
    }

    /// Speaks one line and returns once it has been said.
    fn say(&mut self, line: &str) -> std::io::Result<()> {
        use std::io::{BufRead, Write};
        let line = line.replace(['\r', '\n'], " ");
        writeln!(self.stdin, "{line}")?;
        self.stdin.flush()?;
        let mut ack = String::new();
        if self.stdout.read_line(&mut ack)? == 0 {
            return Err(std::io::ErrorKind::UnexpectedEof.into());
        }
        Ok(())
    }
}

#[cfg(windows)]
impl Drop for Tts {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

/// Start the speaker thread: it takes calls off `queue` and says them in the configured voice.
///
/// Switching the spotter off ends the voice process once the line being spoken is done (at most
/// one short call); the spotter thread empties the queue. A voice that fails to start is retried
/// after a pause rather than on every call.
#[cfg(windows)]
pub fn start(queue: Queue, focus: Focus) {
    const RETRY: Duration = Duration::from_secs(10);
    std::thread::spawn(move || {
        let mut tts: Option<Tts> = None;
        let mut active_voice: Option<Option<String>> = None; // None = not started
        let mut failed_at: Option<Instant> = None;
        loop {
            let next = queue.wait_pop(Duration::from_millis(250));
            let cfg = focus.lock().unwrap().clone();
            if !cfg.enabled {
                tts = None;
                active_voice = None;
                failed_at = None;
                continue;
            }
            if active_voice.as_ref() != Some(&cfg.voice) {
                tts = None;
                failed_at = None;
            }
            if tts.is_none() && failed_at.is_none_or(|t| t.elapsed() >= RETRY) {
                active_voice = Some(cfg.voice.clone());
                tts = Tts::spawn(cfg.voice.as_deref());
                if tts.is_none() {
                    eprintln!("Spotter: failed to start the speech process");
                    failed_at = Some(Instant::now());
                }
            }
            if let (Some(call), Some(t)) = (next, tts.as_mut()) {
                if t.say(&call.text).is_err() {
                    tts = None;
                }
            }
        }
    });
}

/// Returns the names of all installed SAPI voices.
#[cfg(windows)]
pub fn list_voices() -> Vec<String> {
    use std::process::Command;
    let script = "Add-Type -AssemblyName System.Speech;\
        (New-Object System.Speech.Synthesis.SpeechSynthesizer).GetInstalledVoices() |\
        ForEach-Object { $_.VoiceInfo.Name }";
    let Ok(out) = Command::new("powershell")
        .args(["-NoProfile", "-NonInteractive", "-Command", script])
        .output()
    else {
        return vec![];
    };
    String::from_utf8_lossy(&out.stdout)
        .lines()
        .map(|l| l.trim().to_string())
        .filter(|l| !l.is_empty())
        .collect()
}

#[cfg(not(windows))]
pub fn list_voices() -> Vec<String> {
    vec![]
}
