use super::{installed_card, madness_fixture::*};
use forge_native::game::{
    Phase,
    Seat::{One, Two},
    card_identity::PlayerZone,
    madness::{Outlet, OutletDecision},
};

#[test]
fn outletMustWaitOnTheAisOwnTurn() {
    let mut g = ready();
    let outlet = Some(mongrel(&g));
    for timing in PHASES {
        at(&mut g, timing, Two);
        assert!(g.outlet_must_wait(Two, outlet), "{timing:?}");
    }
}

#[test]
fn outletMustWaitOnTheOpponentsTurnUntilTheEndStep() {
    let mut g = ready();
    let outlet = Some(mongrel(&g));
    for timing in PHASES {
        at(&mut g, timing, One);
        assert_eq!(
            g.outlet_must_wait(Two, outlet),
            timing.0 != Phase::End,
            "{timing:?}"
        );
    }
}

#[test]
fn outletNeedsNoWaitingWhenNoMadnessCardIsAtStake() {
    let g = board(&["Forest"], Some("Wild Mongrel"), &["Arrogant Wurm"]);
    assert!(!g.outlet_must_wait(Two, Some(mongrel(&g))));
}

#[test]
fn nothingElseIsEverHeldBack() {
    let mut g = ready();
    g.add_card_to_zone(Two, PlayerZone::Hand, installed_card("Basking Rootwalla"));
    g.add_card_to_zone(Two, PlayerZone::Battlefield, installed_card("Forest"));
    let forest = g.player(Two).battlefield.last().unwrap().id;
    for outlet in [Some(Outlet::Hand(1)), Some(Outlet::Permanent(forest)), None] {
        assert!(!g.outlet_must_wait(Two, outlet));
    }
}

#[test]
fn aDeckWithoutMadnessIsNeverAffected() {
    let g = scenario(
        PLAIN,
        &["Forest", "Forest", "Forest", "Wild Mongrel"],
        &["Basking Rootwalla"],
    );
    assert!(!g.outlet_must_wait(Two, Some(mongrel(&g))));
}

#[test]
fn canPlaySaRefusesTheOutletWhereverTheWindowIsClosed() {
    let mut g = ready();
    let outlet = mongrel(&g);
    for timing in PHASES {
        for seat in [Two, One] {
            if seat == One && timing.0 == Phase::End {
                continue;
            }
            at(&mut g, timing, seat);
            assert!(
                !matches!(
                    g.outlet_decision(Two, outlet),
                    OutletDecision::WillPlay { .. }
                ),
                "{timing:?} {seat:?}"
            );
        }
    }
}

#[test]
fn theRefusalNamesTheReason() {
    let mut g = ready();
    g.phase = Phase::Main2;
    assert_eq!(
        g.outlet_decision(Two, mongrel(&g)),
        OutletDecision::AnotherTime
    );
}

#[test]
fn canPlaySaDoesNotBlockOtherAbilities() {
    let mut g = ready();
    g.add_card_to_zone(Two, PlayerZone::Hand, installed_card("Basking Rootwalla"));
    assert_ne!(
        g.outlet_decision(Two, Outlet::Hand(1)),
        OutletDecision::AnotherTime
    );
}
