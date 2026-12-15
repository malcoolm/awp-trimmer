//! Paměť posledního chybového řádku, aby se stejná chyba při přepínání ploch nevypisovala dokola.

/// Pamatuje si naposledy vypsanou chybu; stejná chyba za sebou se nevypíše znovu.
#[derive(Default)]
pub struct SpaceLog {
    last: Option<String>,
}

impl SpaceLog {
    /// Vrátí řádek k vypsání, jen když je `failure` `Some` a liší se od posledního
    /// vráceného. `None` (úspěch nebo neznámá sestava) paměť vynuluje.
    pub fn report(&mut self, failure: Option<String>) -> Option<String> {
        match failure {
            Some(line) if self.last.as_deref() != Some(line.as_str()) => {
                self.last = Some(line.clone());
                Some(line)
            }
            Some(_) => None,
            None => {
                self.last = None;
                None
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn space_log_reports_first_error() {
        let mut log = SpaceLog::default();
        assert_eq!(log.report(Some("a".into())).as_deref(), Some("a"));
    }

    #[test]
    fn space_log_silences_repeat() {
        let mut log = SpaceLog::default();
        log.report(Some("a".into()));
        assert_eq!(log.report(Some("a".into())), None);
        assert_eq!(log.report(Some("b".into())).as_deref(), Some("b"));
    }

    #[test]
    fn space_log_success_resets() {
        let mut log = SpaceLog::default();
        log.report(Some("a".into()));
        assert_eq!(log.report(None), None);
        assert_eq!(log.report(Some("a".into())).as_deref(), Some("a"));
    }

    #[test]
    fn space_log_seeded_line_silences_same_report() {
        // `refresh` a start zapíšou do čerstvé paměti řádek, který `sync` vypsal; stejná
        // chyba po přepnutí plochy se pak už nevypíše.
        let mut log = SpaceLog::default();
        log.report(Some("a".into()));
        assert_eq!(log.report(Some("a".into())), None);
    }
}
