//! An unattended run: `u` on the Jobs list or on `Run which job?` runs a
//! job (or several, one after another) without stopping to ask, once the
//! [`Warning`] here has been answered `y`.
//!
//! The warning says what will happen on each destination without asking
//! (go ahead after the preview, move moved files, carry changes both ways
//! and merge on a first sync, remove a stale lock) and what will not
//! happen without the user (a folder deleted here is kept and put on hold,
//! a destination where more than half the files on a side would go is
//! skipped). Lines that do not apply to the run's destinations are left
//! out, and `there` becomes `on OneDrive` or `on the drive` when they are
//! all of one kind.

use crossterm::event::{KeyCode, KeyEvent};

use super::accounts::Inline;
use super::batch::seg;
use super::theme::{self, Tone};
use super::Segment;
use crate::model::{Job, Mode};
use crate::sync::reporter::FolderAnswer;
use crate::sync::twoway::{place, send_words};

/// What follows the warning's question.
pub const BACK_NOTE: &str = "n goes back";

/// The warning before an unattended run. `y` starts the run; `n`, Enter,
/// Esc and `q` go back with nothing run.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Warning {
    /// The jobs that will run, in the order they run.
    pub jobs: Vec<String>,
    /// Every destination of those jobs: its type (`onedrive`, `local`)
    /// and its mode.
    pub destinations: Vec<(&'static str, Mode)>,
    /// What this run does with a folder deleted here: keep it (the
    /// default), or delete or restore it as `--folder-deletes` says.
    pub folders: FolderAnswer,
    /// Moved files are sent again rather than moved, and the flag that
    /// says so (`--moves copy`, or `--moves ask`, which cannot ask here).
    pub copy_moves: Option<&'static str>,
    /// A `--dry-run`: only the previews are shown, nothing changes.
    pub dry_run: bool,
    /// The terminal's width: every line is wrapped to it, so the inline
    /// redraw (which counts lines) never meets a wrapped one.
    pub width: Option<usize>,
}

impl Warning {
    /// The warning for these jobs, in the order they run.
    pub fn new(jobs: &[&Job]) -> Self {
        Warning {
            jobs: jobs.iter().map(|j| j.name.clone()).collect(),
            destinations: jobs
                .iter()
                .flat_map(|j| &j.destinations)
                .map(|d| (d.type_name(), d.mode()))
                .collect(),
            folders: FolderAnswer::Keep,
            copy_moves: None,
            dry_run: false,
            width: None,
        }
    }

    /// The type all the destinations of `mode` (all of them for `None`)
    /// share, when they share one.
    fn one_kind(&self, mode: Option<Mode>) -> Option<&'static str> {
        let mut kinds = self
            .destinations
            .iter()
            .filter(|(_, m)| mode.is_none_or(|mode| *m == mode))
            .map(|(k, _)| *k);
        let first = kinds.next()?;
        kinds.all(|k| k == first).then_some(first)
    }

    /// `on OneDrive` or `on the drive` when every destination of `mode`
    /// is of that kind, else `there`.
    fn there(&self, mode: Option<Mode>) -> String {
        match self.one_kind(mode) {
            Some(kind) => format!("on {}", place(kind)),
            None => "there".to_string(),
        }
    }

    fn has(&self, mode: Mode) -> bool {
        self.destinations.iter().any(|(_, m)| *m == mode)
    }

    /// `Run documents without questions?`, `Run 3 jobs without questions?`.
    pub fn title(&self) -> String {
        match self.jobs.as_slice() {
            [one] => format!("Run {one} without questions?"),
            jobs => format!("Run {} jobs without questions?", jobs.len()),
        }
    }

    /// `Run without questions? [y/N]`, `Run all 3 without questions? [y/N]`.
    pub fn question(&self) -> String {
        match self.jobs.len() {
            1 => "Run without questions? [y/N]".to_string(),
            n => format!("Run all {n} without questions? [y/N]"),
        }
    }

    /// What will happen without asking, and what will not without the
    /// user: the lines under the title, before the question. Nothing for
    /// a dry run, which changes nothing.
    pub fn points(&self) -> (Vec<String>, Vec<String>) {
        if self.dry_run {
            return (Vec::new(), Vec::new());
        }
        // Uploaded to OneDrive, copied to a drive, copied when both.
        let words = send_words(self.one_kind(None).unwrap_or("local"));
        let one_way = self.has(Mode::OneWay);
        let two_way = self.has(Mode::TwoWay);
        let mut will = vec![format!(
            "go ahead after the preview and {} new and changed files",
            words.verb
        )];
        if one_way {
            let words = send_words(self.one_kind(Some(Mode::OneWay)).unwrap_or("local"));
            let there = self.there(Some(Mode::OneWay));
            will.push(match self.copy_moves {
                Some(flag) => format!(
                    "{} files that you moved here again, instead of moving them {there} ({flag})",
                    words.verb
                ),
                None => format!(
                    "move files {there} that you moved here, instead of {} them again",
                    words.verbing
                ),
            });
        }
        let mut will_not = Vec::new();
        if two_way {
            let there = self.there(Some(Mode::TwoWay));
            will.push(
                "carry changes and deletions both ways on two-way destinations, and merge \
                 both sides on a first sync or when the sync state has to be rebuilt"
                    .to_string(),
            );
            match self.folders {
                FolderAnswer::Delete => will.push(format!(
                    "delete a folder {there} that you deleted here (--folder-deletes delete)"
                )),
                FolderAnswer::Restore => will.push(format!(
                    "bring a folder that you deleted here back from {} (--folder-deletes restore)",
                    match self.one_kind(Some(Mode::TwoWay)) {
                        Some(kind) => place(kind),
                        None => "the destination",
                    }
                )),
                _ => will_not.push(format!(
                    "delete a folder {there} that you deleted here: the folder is kept and put \
                     on hold"
                )),
            }
            // Only two-way destinations have bisync's lock.
            will.push("remove a stale lock left by a stopped run".to_string());
            will_not.push(
                "delete more than half the files on a side, or copy every file because all of \
                 them changed: that destination is skipped"
                    .to_string(),
            );
        }
        (will, will_not)
    }

    /// Applies one key: `Some(true)` to run, `Some(false)` to go back,
    /// `None` to carry on. The default is no.
    pub fn handle_key(&mut self, key: KeyEvent) -> Option<bool> {
        match key.code {
            KeyCode::Char('y') | KeyCode::Char('Y') => Some(true),
            KeyCode::Char('n')
            | KeyCode::Char('N')
            | KeyCode::Char('q')
            | KeyCode::Enter
            | KeyCode::Esc => Some(false),
            _ => None,
        }
    }

    /// The warning's lines, each wrapped to the width (a bullet's further
    /// lines under its text).
    pub fn segments(&self) -> Vec<Vec<Segment>> {
        // A line never reaches the last column, where terminals wrap.
        let columns = self
            .width
            .map_or(usize::MAX, |w| w.saturating_sub(1).max(20));
        let text = |lines: &mut Vec<Vec<Segment>>, text: &str, tone: Tone| {
            for piece in super::wrap(text, columns.saturating_sub(2)) {
                lines.push(vec![seg(format!("  {piece}"), tone)]);
            }
        };
        let bullet = |lines: &mut Vec<Vec<Segment>>, text: &str| {
            for (i, piece) in super::wrap(text, columns.saturating_sub(6))
                .into_iter()
                .enumerate()
            {
                if i == 0 {
                    lines.push(vec![
                        seg("    ", Tone::Plain),
                        seg(theme::DOT, Tone::Dim),
                        seg(format!(" {piece}"), Tone::Plain),
                    ]);
                } else {
                    lines.push(vec![seg(format!("      {piece}"), Tone::Plain)]);
                }
            }
        };
        let mut lines = Vec::new();
        text(&mut lines, &self.title(), Tone::Bold);
        lines.push(Vec::new());
        let (will, will_not) = self.points();
        if self.dry_run {
            text(
                &mut lines,
                "This is a dry run: OneFolder will show each destination's preview without \
                 stopping to ask, and change nothing.",
                Tone::Plain,
            );
        } else {
            text(
                &mut lines,
                "OneFolder will not stop to ask. On each destination it will",
                Tone::Plain,
            );
        }
        for point in &will {
            bullet(&mut lines, point);
        }
        if !will_not.is_empty() {
            lines.push(Vec::new());
            text(&mut lines, "It will not, without you", Tone::Plain);
            for point in &will_not {
                bullet(&mut lines, point);
            }
        }
        lines.push(Vec::new());
        let question = format!("  {}", self.question());
        let note = format!("   {BACK_NOTE}");
        if super::width(&question) + super::width(&note) <= columns {
            lines.push(vec![seg(question, Tone::Accent), seg(note, Tone::Dim)]);
        } else {
            lines.push(vec![seg(question, Tone::Accent)]);
            lines.push(vec![seg(format!("  {BACK_NOTE}"), Tone::Dim)]);
        }
        lines
    }
}

impl Inline for Warning {
    type Out = ();
    fn set_width(&mut self, width: Option<usize>) {
        self.width = width;
    }
    fn segments(&self) -> Vec<Vec<Segment>> {
        Warning::segments(self)
    }
    fn key(&mut self, key: KeyEvent) -> Option<Option<()>> {
        self.handle_key(key).map(|run| run.then_some(()))
    }
    /// `  Run documents without questions? yes`.
    fn answer_line(&self, _: &(), colour: bool) -> String {
        format!(
            "  {} yes\n",
            theme::paint(&self.title(), Tone::Bold, colour)
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::Destination;
    use crossterm::event::KeyModifiers;

    fn key(code: KeyCode) -> KeyEvent {
        KeyEvent::new(code, KeyModifiers::NONE)
    }

    fn text(w: &Warning) -> String {
        w.segments()
            .iter()
            .map(|l| l.iter().map(|(t, _)| t.as_str()).collect::<String>())
            .collect::<Vec<_>>()
            .join("\n")
    }

    fn job(name: &str, destinations: &[(&str, Mode)]) -> Job {
        let mut job = Job::new(name, format!("/Users/me/{name}"));
        for (i, (kind, mode)) in destinations.iter().enumerate() {
            let id = format!("d-{i:04}");
            let mut d = if *kind == "onedrive" {
                Destination::onedrive(id, "work".into(), format!("Backups/{name}"), *mode)
            } else {
                Destination::local(id, format!("/Volumes/Backup/{name}"))
            };
            d.set_mode(*mode);
            job.destinations.push(d);
        }
        job
    }

    #[test]
    fn the_warning_for_one_job_of_both_kinds_and_modes() {
        let documents = job(
            "documents",
            &[("onedrive", Mode::TwoWay), ("local", Mode::OneWay)],
        );
        let w = Warning::new(&[&documents]);
        assert_eq!(
            text(&w),
            "  Run documents without questions?

  OneFolder will not stop to ask. On each destination it will
    · go ahead after the preview and copy new and changed files
    · move files on the drive that you moved here, instead of copying them again
    · carry changes and deletions both ways on two-way destinations, and merge both sides on a first sync or when the sync state has to be rebuilt
    · remove a stale lock left by a stopped run

  It will not, without you
    · delete a folder on OneDrive that you deleted here: the folder is kept and put on hold
    · delete more than half the files on a side, or copy every file because all of them changed: that destination is skipped

  Run without questions? [y/N]   n goes back"
        );
    }

    /// The run's own options: `--folder-deletes delete` or `restore` moves
    /// the folder line under what it will do, `--moves copy` (or `ask`,
    /// which cannot ask) says the files are sent again, never moved.
    #[test]
    fn the_warning_follows_the_runs_options() {
        let documents = job(
            "documents",
            &[("onedrive", Mode::TwoWay), ("local", Mode::OneWay)],
        );
        let mut w = Warning::new(&[&documents]);
        w.folders = FolderAnswer::Delete;
        w.copy_moves = Some("--moves copy");
        assert_eq!(
            text(&w),
            "  Run documents without questions?

  OneFolder will not stop to ask. On each destination it will
    · go ahead after the preview and copy new and changed files
    · copy files that you moved here again, instead of moving them on the drive (--moves copy)
    · carry changes and deletions both ways on two-way destinations, and merge both sides on a first sync or when the sync state has to be rebuilt
    · delete a folder on OneDrive that you deleted here (--folder-deletes delete)
    · remove a stale lock left by a stopped run

  It will not, without you
    · delete more than half the files on a side, or copy every file because all of them changed: that destination is skipped

  Run without questions? [y/N]   n goes back"
        );
        assert!(!text(&w).contains("kept and put on hold"));
        w.folders = FolderAnswer::Restore;
        let (will, will_not) = w.points();
        assert!(will.contains(
            &"bring a folder that you deleted here back from OneDrive (--folder-deletes restore)"
                .to_string()
        ));
        assert_eq!(will_not.len(), 1);
        // A one-way destination on OneDrive with `--moves ask`.
        let photos = job("photos", &[("onedrive", Mode::OneWay)]);
        let mut w = Warning::new(&[&photos]);
        w.copy_moves = Some("--moves ask");
        assert_eq!(
            w.points().0[1],
            "upload files that you moved here again, instead of moving them on OneDrive \
             (--moves ask)"
        );
    }

    /// A dry run lists nothing it will not do: only the previews.
    #[test]
    fn the_warning_for_a_dry_run() {
        let documents = job(
            "documents",
            &[("onedrive", Mode::TwoWay), ("local", Mode::OneWay)],
        );
        let mut w = Warning::new(&[&documents]);
        w.dry_run = true;
        w.folders = FolderAnswer::Delete;
        assert_eq!(
            text(&w),
            "  Run documents without questions?

  This is a dry run: OneFolder will show each destination's preview without stopping to ask, and change nothing.

  Run without questions? [y/N]   n goes back"
        );
    }

    #[test]
    fn the_warning_wraps_to_the_width() {
        let documents = job(
            "documents",
            &[("onedrive", Mode::TwoWay), ("local", Mode::OneWay)],
        );
        let mut w = Warning::new(&[&documents]);
        w.width = Some(70);
        let shown = text(&w);
        assert!(shown.lines().all(|l| crate::ui::width(l) < 70), "{shown}");
        assert!(
            shown.contains(
                "    · carry changes and deletions both ways on two-way destinations,\n      \
                 and merge both sides on a first sync or when the sync state has"
            ),
            "{shown}"
        );
        // Too narrow for the note after the question: under it.
        w.width = Some(40);
        let shown = text(&w);
        assert!(
            shown.ends_with("  Run without questions? [y/N]\n  n goes back"),
            "{shown}"
        );
        assert!(shown.lines().all(|l| crate::ui::width(l) < 40), "{shown}");
    }

    #[test]
    fn lines_that_do_not_apply_are_left_out() {
        // One-way only, all OneDrive: uploaded, no stale lock (only
        // two-way destinations have one), nothing under "It will not".
        let photos = job("photos", &[("onedrive", Mode::OneWay)]);
        let w = Warning::new(&[&photos]);
        assert_eq!(
            text(&w),
            "  Run photos without questions?

  OneFolder will not stop to ask. On each destination it will
    · go ahead after the preview and upload new and changed files
    · move files on OneDrive that you moved here, instead of uploading them again

  Run without questions? [y/N]   n goes back"
        );
        // Two-way only, on drives: no moves line.
        let records = job("records", &[("local", Mode::TwoWay)]);
        let (will, will_not) = Warning::new(&[&records]).points();
        assert_eq!(
            will,
            [
                "go ahead after the preview and copy new and changed files",
                "carry changes and deletions both ways on two-way destinations, and merge both \
                 sides on a first sync or when the sync state has to be rebuilt",
                "remove a stale lock left by a stopped run",
            ]
        );
        assert_eq!(
            will_not[0],
            "delete a folder on the drive that you deleted here: the folder is kept and put on \
             hold"
        );
        // Two-way destinations of both kinds: "there".
        let both = job(
            "both",
            &[("local", Mode::TwoWay), ("onedrive", Mode::TwoWay)],
        );
        let (_, will_not) = Warning::new(&[&both]).points();
        assert!(will_not[0].starts_with("delete a folder there that you deleted here"));
    }

    #[test]
    fn the_warning_for_several_jobs() {
        let a = job("documents", &[("onedrive", Mode::OneWay)]);
        let b = job("records", &[("local", Mode::OneWay)]);
        let c = job("photos", &[("local", Mode::TwoWay)]);
        let w = Warning::new(&[&a, &b, &c]);
        let shown = text(&w);
        assert!(
            shown.starts_with("  Run 3 jobs without questions?\n"),
            "{shown}"
        );
        assert!(
            shown.ends_with("  Run all 3 without questions? [y/N]   n goes back"),
            "{shown}"
        );
        // Both kinds: copy, and "there" for the one-way moves.
        assert!(shown.contains("· go ahead after the preview and copy new and changed files"));
        assert!(
            shown.contains("· move files there that you moved here, instead of copying them again")
        );
        // The two-way destinations are all on drives.
        assert!(shown.contains("· delete a folder on the drive that you deleted here"));
    }

    #[test]
    fn y_runs_and_everything_else_goes_back() {
        let photos = job("photos", &[("onedrive", Mode::OneWay)]);
        let mut w = Warning::new(&[&photos]);
        assert_eq!(w.handle_key(key(KeyCode::Char('y'))), Some(true));
        assert_eq!(w.handle_key(key(KeyCode::Char('Y'))), Some(true));
        for code in [
            KeyCode::Char('n'),
            KeyCode::Char('N'),
            KeyCode::Char('q'),
            KeyCode::Enter,
            KeyCode::Esc,
        ] {
            assert_eq!(w.handle_key(key(code)), Some(false), "{code:?}");
        }
        assert_eq!(w.handle_key(key(KeyCode::Char('x'))), None);
        assert_eq!(w.handle_key(key(KeyCode::Down)), None);
        assert_eq!(w.key(key(KeyCode::Char('y'))), Some(Some(())));
        assert_eq!(w.key(key(KeyCode::Enter)), Some(None));
        assert_eq!(
            w.answer_line(&(), false),
            "  Run photos without questions? yes\n"
        );
    }
}
