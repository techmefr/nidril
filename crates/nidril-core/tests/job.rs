use nidril_core::job::{JobState, JobState::*, Observation};

const ALL: [JobState; 9] = [
    Requested,
    Planned,
    AwaitingApproval,
    Queued,
    Running,
    Succeeded,
    Failed,
    Cancelled,
    Unknown,
];

const LEGAL: [(JobState, JobState); 17] = [
    (Requested, Planned),
    (Requested, Failed),
    (Requested, Cancelled),
    (Planned, AwaitingApproval),
    (Planned, Queued),
    (Planned, Failed),
    (Planned, Cancelled),
    (AwaitingApproval, Queued),
    (AwaitingApproval, Failed),
    (AwaitingApproval, Cancelled),
    (Queued, Running),
    (Queued, Failed),
    (Queued, Cancelled),
    (Running, Succeeded),
    (Running, Failed),
    (Running, Cancelled),
    (Running, Unknown),
];

#[test]
fn only_listed_transitions_are_accepted() {
    for from in ALL {
        for to in ALL {
            assert_eq!(
                from.advance(to).is_ok(),
                LEGAL.contains(&(from, to)),
                "{from:?} -> {to:?}"
            );
        }
    }
}

#[test]
fn losing_a_worker_never_produces_success() {
    for state in ALL {
        let after = state.worker_lost();
        assert!(after != Succeeded || state == Succeeded, "{state:?}");
    }
    assert_eq!(Running.worker_lost(), Unknown);
    assert_eq!(Queued.worker_lost(), Queued);
}

#[test]
fn a_job_in_doubt_is_settled_only_by_observation() {
    assert_eq!(Unknown.reconcile(Observation::Applied), Ok(Succeeded));
    assert_eq!(Unknown.reconcile(Observation::NotApplied), Ok(Failed));
    for state in ALL {
        if state != Unknown {
            assert!(state.reconcile(Observation::Applied).is_err(), "{state:?}");
        }
    }
}

#[test]
fn final_states_cannot_be_left() {
    for state in ALL.into_iter().filter(|s| s.is_final()) {
        assert!(ALL.into_iter().all(|to| state.advance(to).is_err()));
    }
}
