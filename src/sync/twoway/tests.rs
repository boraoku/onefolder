use super::*;

#[test]
fn short_dates() {
    assert_eq!(short_date("2026-10-13T09:41:02+11:00"), "13 Oct");
    assert_eq!(short_date("2026-01-05T09:41:02+11:00"), "5 Jan");
    assert_eq!(short_date("odd"), "odd");
}

#[test]
fn conflict_lines() {
    assert_eq!(
        conflict_line("Notes/plan.md", Some("Notes/plan.conflict-2026-10-13-1.md")),
        "Notes/plan.md → Notes/plan.conflict-2026-10-13-1.md"
    );
    assert_eq!(conflict_line("a", None), "a");
    assert_eq!(place("onedrive"), "OneDrive");
    assert_eq!(place("local"), "the drive");
}

/// `--yes` removes a stale bisync lock without asking, on a terminal too
/// (and so do an unattended run and a batch's yes to the rest, which set
/// it); without it a terminal asks and no terminal leaves it.
#[test]
fn a_stale_lock_is_removed_with_yes_without_asking() {
    let asked = std::cell::Cell::new(false);
    let ask = |answer: bool| {
        let asked = &asked;
        move || {
            asked.set(true);
            answer
        }
    };
    assert!(remove_stale_lock(true, true, ask(false)));
    assert!(!asked.get(), "--yes on a terminal does not ask");
    assert!(remove_stale_lock(true, false, ask(false)));
    assert!(!asked.get());
    assert!(remove_stale_lock(false, true, ask(true)));
    assert!(asked.get());
    asked.set(false);
    assert!(!remove_stale_lock(false, true, ask(false)));
    assert!(asked.get());
    asked.set(false);
    assert!(!remove_stale_lock(false, false, ask(true)));
    assert!(!asked.get(), "nobody to ask without a terminal");
}

/// A plan that needs confirming, where nobody can confirm it: without a
/// terminal the reason points at a run on one, in an unattended run at an
/// ordinary run with Enter.
#[test]
fn the_reason_a_plan_that_needs_confirming_was_not_run() {
    let what = "6 of 10 files and folders (60.0%) would be deleted on OneDrive";
    assert_eq!(
        needs_confirming_reason(what, "documents", false),
        "not run: 6 of 10 files and folders (60.0%) would be deleted on OneDrive, which needs \
         confirming on a terminal (onefolder run documents)"
    );
    assert_eq!(
        needs_confirming_reason(what, "documents", true),
        "not run: 6 of 10 files and folders (60.0%) would be deleted on OneDrive, which needs \
         confirming (run documents with Enter)"
    );
}
