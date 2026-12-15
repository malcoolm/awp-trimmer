//! Odpočet ustálení: akce proběhne, až po posledním spuštění uplyne zadaná doba.

use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};
use std::thread;
use std::time::Duration;

/// Odpočet ustálení nezávislý na Tauri: z dávky rychle po sobě jdoucích spuštění proběhne
/// jen akce posledního, a to až `delay` po něm.
///
/// Nic se nedotazuje periodicky: každé spuštění založí vlákno, které jen jednou počká
/// `delay` a pak porovná číslo generace. Pokud mezitím přišlo další spuštění, generace už
/// není jeho a akce se zahodí.
///
/// Ve vzácném souběhu (nový `trigger` přijde těsně poté, co starší vlákno zkontrolovalo svou
/// generaci) proběhne i akce staršího spuštění. Akce proto musí být idempotentní.
pub struct Settle {
    delay: Duration,
    generation: Arc<AtomicU64>,
    /// Generace posledního spuštění, jehož odpočet doběhl (nastaví se těsně před akcí).
    settled: Arc<AtomicU64>,
}

impl Settle {
    pub fn new(delay: Duration) -> Settle {
        Settle {
            delay,
            generation: Arc::new(AtomicU64::new(0)),
            settled: Arc::new(AtomicU64::new(0)),
        }
    }

    /// Zda je některé spuštění ještě nevyřízené: od `trigger` do chvíle, kdy poslední
    /// spuštění doběhne odpočet (příznak se shodí těsně před voláním akce).
    ///
    /// Ve vzácném souběhu popsaném výše může proběhnout i akce staršího spuštění; nevadí,
    /// akce je idempotentní.
    // Použije ho až obsluha změny plochy (Task 2, #11).
    #[allow(dead_code)]
    pub fn is_pending(&self) -> bool {
        self.generation.load(Ordering::SeqCst) != self.settled.load(Ordering::SeqCst)
    }

    /// (Znovu) spustí odpočet; `f` proběhne v jiném vlákně, jen pokud do konce odpočtu
    /// nepřijde další `trigger`.
    pub fn trigger(&self, f: impl FnOnce() + Send + 'static) {
        let mine = self.generation.fetch_add(1, Ordering::SeqCst) + 1;
        let generation = Arc::clone(&self.generation);
        let settled = Arc::clone(&self.settled);
        let delay = self.delay;
        thread::spawn(move || {
            thread::sleep(delay);
            if generation.load(Ordering::SeqCst) == mine {
                settled.store(mine, Ordering::SeqCst);
                f();
            }
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::mpsc::{self, RecvTimeoutError};
    use std::time::Instant;

    const DELAY: Duration = Duration::from_millis(200);

    #[test]
    fn runs_after_delay() {
        let settle = Settle::new(DELAY);
        let (tx, rx) = mpsc::channel();
        let start = Instant::now();
        settle.trigger(move || tx.send(start.elapsed()).unwrap());
        let elapsed = rx.recv_timeout(Duration::from_secs(2)).unwrap();
        assert!(elapsed >= DELAY, "proběhlo už po {elapsed:?}");
    }

    #[test]
    fn burst_runs_once() {
        let settle = Settle::new(DELAY);
        let (tx, rx) = mpsc::channel();
        for i in 0..5 {
            let tx = tx.clone();
            settle.trigger(move || tx.send(i).unwrap());
            thread::sleep(Duration::from_millis(10));
        }
        assert_eq!(rx.recv_timeout(Duration::from_secs(2)), Ok(4));
        assert_eq!(
            rx.recv_timeout(Duration::from_millis(600)),
            Err(RecvTimeoutError::Timeout)
        );
    }

    #[test]
    fn separate_triggers_both_run() {
        let settle = Settle::new(DELAY);
        let (tx, rx) = mpsc::channel();
        let first = tx.clone();
        settle.trigger(move || first.send(1).unwrap());
        thread::sleep(Duration::from_millis(600));
        settle.trigger(move || tx.send(2).unwrap());
        assert_eq!(rx.recv_timeout(Duration::from_secs(2)), Ok(1));
        assert_eq!(rx.recv_timeout(Duration::from_secs(2)), Ok(2));
    }

    #[test]
    fn not_pending_initially() {
        assert!(!Settle::new(DELAY).is_pending());
    }

    #[test]
    fn pending_until_action_runs() {
        let settle = Settle::new(DELAY);
        let (tx, rx) = mpsc::channel();
        settle.trigger(move || tx.send(()).unwrap());
        assert!(settle.is_pending());
        rx.recv_timeout(Duration::from_secs(2)).unwrap();
        assert!(!settle.is_pending());
    }

    #[test]
    fn burst_pending_until_last() {
        // Vlastní delší odpočet se širokými rezervami (rezerva 200 ms za prvním a 300 ms před druhým odpočtem):
        // první končí v ≈1000 ms, druhý v ≈1500 ms, kontrola proběhne v ≈1200 ms.
        let settle = Settle::new(Duration::from_millis(1000));
        let (tx, rx) = mpsc::channel();
        settle.trigger(|| {});
        thread::sleep(Duration::from_millis(500));
        settle.trigger(move || tx.send(()).unwrap());
        thread::sleep(Duration::from_millis(700)); // první odpočet doběhl, druhý ještě ne
        assert!(settle.is_pending());
        rx.recv_timeout(Duration::from_secs(3)).unwrap();
        assert!(!settle.is_pending());
    }
}
