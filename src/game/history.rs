//! Checkpoints for the live rules engine. Static field accessors allow the recorder
//! to compare borrowed game data and clone only the values that actually changed.
pub(super) mod priority;
use super::*;
use crate::memento::{Mark, NodeView, Recorder, SnapshotNode, Splice};
use std::mem::{size_of, size_of_val};
use std::ops::{Deref, DerefMut};
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};

/// Track complex spell/trigger queues at their mutation boundary. Forks share a
/// version until a mutable borrow. Versions are allocated only during checkpointing.
#[derive(Debug, Default)]
pub(super) struct Tracked<T> {
    value: T,
    version: AtomicU64,
}
impl<T: Clone> Clone for Tracked<T> {
    fn clone(&self) -> Self {
        Self {
            value: self.value.clone(),
            version: AtomicU64::new(self.version.load(Ordering::Relaxed)),
        }
    }
}
impl<T> Deref for Tracked<T> {
    type Target = T;
    fn deref(&self) -> &T {
        &self.value
    }
}
impl<T> DerefMut for Tracked<T> {
    fn deref_mut(&mut self) -> &mut T {
        *self.version.get_mut() = 0;
        &mut self.value
    }
}
impl<T> Tracked<T> {
    fn version(&self) -> u64 {
        static NEXT: AtomicU64 = AtomicU64::new(1);
        let id = self.version.load(Ordering::Relaxed);
        if id != 0 {
            return id;
        }
        let id = NEXT.fetch_add(1, Ordering::Relaxed);
        match self
            .version
            .compare_exchange(0, id, Ordering::Relaxed, Ordering::Relaxed)
        {
            Ok(_) => id,
            Err(assigned) => assigned,
        }
    }
}
#[derive(Clone, Copy, Hash, PartialEq, Eq)]
enum Key {
    Game(&'static str),
    Player(Seat, &'static str),
}
struct Access<'a, T> {
    seat: Seat,
    read: for<'g> fn(&'g Game<'a>, Seat) -> &'g T,
    write: for<'g> fn(&'g mut Game<'a>, Seat) -> &'g mut T,
}
impl<T> Copy for Access<'_, T> {}
impl<T> Clone for Access<'_, T> {
    fn clone(&self) -> Self {
        *self
    }
}
impl<'a, T> Access<'a, T> {
    fn get<'g>(&self, g: &'g Game<'a>) -> &'g T {
        (self.read)(g, self.seat)
    }
    fn set(&self, g: &mut Game<'a>, v: T) {
        *(self.write)(g, self.seat) = v;
    }
}

trait SavedField<'a>: Send + Sync + std::panic::RefUnwindSafe {
    fn matches(&self, g: &Game<'a>) -> bool;
    fn write(&self, g: &mut Game<'a>);
    fn bytes(&self) -> usize;
}
struct Field<'a, T> {
    slot: Access<'a, T>,
    value: T,
    equal: fn(&T, &T) -> bool,
    heap: fn(&T) -> usize,
}
impl<'a, T: Clone + Send + Sync + std::panic::RefUnwindSafe + 'a> SavedField<'a> for Field<'a, T> {
    fn matches(&self, g: &Game<'a>) -> bool {
        (self.equal)(&self.value, self.slot.get(g))
    }
    fn write(&self, g: &mut Game<'a>) {
        self.slot.set(g, self.value.clone());
    }
    fn bytes(&self) -> usize {
        size_of::<Self>() + (self.heap)(&self.value)
    }
}
#[derive(Clone)]
struct Column<'a, T> {
    slot: Access<'a, Vec<T>>,
    values: Vec<T>,
}
impl<'a, T: Clone> Column<'a, T> {
    fn restore(&self, game: &mut Game<'a>, same: impl Fn(&T, &T) -> bool) {
        if let Some(splice) = Splice::between(&self.values, self.slot.get(game), same) {
            splice.rewind((self.slot.write)(game, self.slot.seat));
        }
    }
}
#[derive(Clone)]
enum Saved<'a> {
    Field(Arc<dyn SavedField<'a> + 'a>),
    Cards(Column<'a, Card<'a>>),
    Battlefield(Column<'a, InPlay<'a>>),
    Log(Column<'a, GameLogEntry>),
}
enum Patch<'a> {
    Replace(Saved<'a>),
    Cards(Splice<Card<'a>>),
    Battlefield(Splice<InPlay<'a>>),
    Log(Splice<GameLogEntry>),
}
impl<'a> Saved<'a> {
    fn reverse_live(&self, g: &Game<'a>) -> Option<Patch<'a>> {
        match self {
            Self::Field(v) => (!v.matches(g)).then(|| Patch::Replace(self.clone())),
            Self::Cards(c) => {
                Splice::between(&c.values, c.slot.get(g), Card::same_checkpoint).map(Patch::Cards)
            }
            Self::Battlefield(c) => {
                Splice::between(&c.values, c.slot.get(g), InPlay::same_checkpoint)
                    .map(Patch::Battlefield)
            }
            Self::Log(c) => {
                Splice::between(&c.values, c.slot.get(g), PartialEq::eq).map(Patch::Log)
            }
        }
    }
    fn write(&self, g: &mut Game<'a>) {
        match self {
            Self::Field(v) => {
                if !v.matches(g) {
                    v.write(g);
                }
            }
            Self::Cards(c) => c.restore(g, Card::same_checkpoint),
            Self::Battlefield(c) => c.restore(g, InPlay::same_checkpoint),
            Self::Log(c) => c.restore(g, PartialEq::eq),
        }
    }
}
impl<'a> SnapshotNode for Saved<'a> {
    type Patch = Patch<'a>;
    fn reverse_patch(&self, next: &Self) -> Option<Self::Patch> {
        match (self, next) {
            (Self::Cards(a), Self::Cards(b)) => {
                Splice::between(&a.values, &b.values, Card::same_checkpoint).map(Patch::Cards)
            }
            (Self::Battlefield(a), Self::Battlefield(b)) => {
                Splice::between(&a.values, &b.values, InPlay::same_checkpoint)
                    .map(Patch::Battlefield)
            }
            (Self::Log(a), Self::Log(b)) => {
                Splice::between(&a.values, &b.values, PartialEq::eq).map(Patch::Log)
            }
            (Self::Field(a), Self::Field(b)) if Arc::ptr_eq(a, b) => None,
            _ => Some(Patch::Replace(self.clone())),
        }
    }
    fn rewind(&mut self, patch: Self::Patch) {
        match (self, patch) {
            (node, Patch::Replace(old)) => *node = old,
            (Self::Cards(c), Patch::Cards(p)) => p.rewind(&mut c.values),
            (Self::Battlefield(c), Patch::Battlefield(p)) => p.rewind(&mut c.values),
            (Self::Log(c), Patch::Log(p)) => p.rewind(&mut c.values),
            _ => unreachable!("checkpoint field changed type"),
        }
    }
    fn heap_bytes(&self) -> usize {
        match self {
            Self::Field(v) => v.bytes(),
            Self::Cards(c) => size_of_val(c.values.as_slice()),
            Self::Battlefield(c) => size_of_val(c.values.as_slice()),
            Self::Log(c) => size_of_val(c.values.as_slice()),
        }
    }
    fn patch_heap_bytes(p: &Self::Patch) -> usize {
        match p {
            Patch::Replace(n) => n.heap_bytes(),
            Patch::Cards(v) => size_of_val(v.removed()),
            Patch::Battlefield(v) => size_of_val(v.removed()),
            Patch::Log(v) => size_of_val(v.removed()),
        }
    }
}
struct Live<'g, 'a, F> {
    game: &'g Game<'a>,
    save: F,
}
impl<'a, F: Fn() -> Saved<'a>> NodeView<Saved<'a>> for Live<'_, 'a, F> {
    fn snapshot(&self) -> Saved<'a> {
        (self.save)()
    }
    fn reverse_from(&self, old: &Saved<'a>) -> Option<Patch<'a>> {
        old.reverse_live(self.game)
    }
}

macro_rules! saved_field {
    ($g:expr,$slot:expr,field,$eq:expr,$heap:expr) => {{
        let slot = $slot;
        Saved::Field(Arc::new(Field {
            value: slot.get($g).clone(),
            slot,
            equal: $eq,
            heap: $heap,
        }))
    }};
    ($g:expr,$slot:expr,value) => {
        saved_field!($g, $slot, field, PartialEq::eq, |_| 0)
    };
    ($g:expr,$slot:expr,list) => {
        saved_field!($g, $slot, field, PartialEq::eq, |v| size_of_val(
            v.as_slice()
        ))
    };
    ($g:expr,$slot:expr,phased) => {
        saved_field!(
            $g,
            $slot,
            field,
            |a, b| a.len() == b.len() && a.iter().zip(b).all(|(a, b)| a.same_checkpoint(b)),
            |v| size_of_val(v.as_slice())
        )
    };
    ($g:expr,$slot:expr,departed) => {
        saved_field!(
            $g,
            $slot,
            field,
            |a, b| a.len() == b.len() && a.iter().zip(b).all(|(a, b)| a.same_checkpoint(b)),
            |v| size_of_val(v.as_slice())
        )
    };
    ($g:expr,$slot:expr,tracked) => {{
        let slot = $slot;
        slot.get($g).version();
        saved_field!($g, slot, field, |a, b| a.version() == b.version(), |_| 0)
    }};
    ($g:expr,$slot:expr,$column:ident) => {{
        let slot = $slot;
        Saved::$column(Column {
            values: slot.get($g).clone(),
            slot,
        })
    }};
}

macro_rules! capture_fields {
    ($g:ident,$emit:ident, $scope:ident, $owner:ident, $seat:expr, $source:expr,
        skip [$($skip:ident),*], $($kind:ident [$($field:ident),*]),+ $(,)?) => {{
        // Exhaustiveness makes a newly added game field a compile-time decision.
        let $owner { $($skip:_,)* $($($field:_,)*)+ } = $source;
        $($(capture_fields!(@one $scope,$g,$emit,$seat,$field,$kind);)*)+
    }};
    (@one game,$g:ident,$emit:ident,$seat:expr,$f:ident,$kind:ident)=>{
        $emit(Key::Game(stringify!($f)),&Live{game:$g,save:||saved_field!($g,
            Access{seat:$seat,read:|g,_|&g.$f,write:|g,_|&mut g.$f},$kind)})
    };
    (@one player,$g:ident,$emit:ident,$seat:expr,$f:ident,$kind:ident)=>{
        $emit(Key::Player($seat,stringify!($f)),&Live{game:$g,save:||saved_field!($g,
            Access{seat:$seat,read:|g,s|&g.players[s as usize].$f,write:|g,s|&mut g.players[s as usize].$f},$kind)})
    };
}

fn visit_game<'a>(g: &Game<'a>, emit: &mut dyn FnMut(Key, &dyn NodeView<Saved<'a>>)) {
    capture_fields!(g,emit,game,Game,Seat::One,g,
        skip [search_statistics, players, board_id, undo_enabled, undo_marks, undo_epoch, priority_undo],
        value [
            last_card_id, rng, match_strength, search_simulation, checking_one_play, seen_imprinted_mana, deferring_payment_triggers, observed_damage, events, has_activation_discounts,
            last_effect_timestamp, land_animation_stamps, turn, starting_player, turns_started, animations_until_next_turn, activation_history,
            blink_history, entry_activation_counts, active, phase, combat_step, extra_combats, declared_blocks, proposed_blocks, outcome, end_reason, token_pins,
            normal_next, table, delayed_loss, graveyard_moves, control, turn_control, end_step_tokens, end_step_land_untaps,
            end_step_card_returns, turn_damage_restrictions, first_draw_in_step_done, next_spell, spells_cast_this_turn,
            spells_cast_last_turn, departure_turn, battlefield_graveyard_visits,
            prefer_death_token_replacement, prefer_void_counter_replacement, pacts, next_upkeep_draws, next_upkeep_rebounds, expire_team_pumps,
            dredge_decks, madness_decks, library_out_decks, doomsday_decks
        ],
        list [
            land_effects, activated_ability_grants, characteristic_sources, applied_anthems, inherited_anthems, pending_extra, end_step_casts, delayed_poison, end_exiles,
            end_graveyard_returns, end_sacrifices, loyalty_exiles, creature_damage_this_turn, block_requirements
        ],
        Log [log],
        tracked [stack, pending_triggers],
        departed [departed],
    );
    for &seat in g.seats() {
        capture_fields!(g,emit,player,Player,seat,g.player(seat),
            skip [],
            value [
                starting_life, life, poison, scry_this_turn, explored_this_turn, surveil_this_turn, energy, experience, tickets, shield,
                lands_skip_next_untap,
                speed, speed_trigger_turn, seen_start_engines,
                controller, ai_mode, monte_carlo, danger_thresholds, play_aggro, scry_settings,
                deck_plan, registered_key_cards, registered_mana_demand, response_search, revealed_top, commander_plan,
                failed_draw, life_lost_since_priority, life_lost_this_turn, damage_received_this_turn, life_gained_this_turn, descended_this_turn,
                nonland_entries_this_turn, land_entries_this_turn, next_permanent, next_graveyard, next_exile,
                graveyard_has_watched_deaths, graveyard_has_combat_returns, graveyard_has_entry_returns, has_phasing,
                had_draw_trigger, seen_draw_limit, seen_draw_replacement, seen_single_draw_replacement, seen_life_gain_replacement, draws_this_turn, extra_draws_this_turn, has_anthem_source, graveyard_anthem_visits, seen_world, seen_ward, seen_target_triggers,
                discards_this_turn, seen_room, seen_sacrifice_tutor, seen_enchantment_trigger, seen_phase_sacrifice, seen_phase_trigger, seen_attack_counter_doubler,
                seen_spell_copy_trigger, seen_life_change_trigger,
                has_combat_token_trigger, has_discard_batch_trigger, has_cost_source, has_cast_restrictions, seen_activation_restriction,
                seen_battlefield_activation_restriction, battlefield_activation_blocks,
                seen_equip_permission, seen_equipped_subtype, last_equip_turn,
                has_granted_exile, has_alternate_mana, has_auras, seen_control_aura, seen_artifact_equipment_layer, lattice_colorless, lattice_mana,
                seen_damage_rules, seen_graveyard_text, seen_conditional_characteristics, seen_creature_ability_loss, creature_layers, cannot_gain_life, damage_withers,
                seen_red_damage_counters,
                damage_unpreventable, has_damage_replacement, has_life_gain_triggers,
                entry_choices, entry_life_choices, entry_look_choices, entry_reveal_choices, entry_sacrifice_choices, riot_choices, seen_land_graveyard_trigger, seen_land_play_trigger,
                seen_extra_land_plays, last_power_up_turn, last_exhaust_turn, seen_zone_trigger_rule, seen_source_trigger_rule, seen_add_chosen_type,
                seen_graveyard_departure,
                seen_batch_entry_trigger, seen_departure_experience, seen_departure_counters, seen_permanent_graveyard_energy, seen_owned_graveyard_counter_removal, seen_artifact_death_recovery,
                seen_opposing_death_tokens,
                seen_counter_draw, seen_training, seen_loyalty, seen_board_abilities, seen_counter_transfer, seen_saga, seen_battle,
                seen_plus_counter_trigger,
                seen_controlled_board_grant, seen_equipment_board_grant, seen_state_sacrifice, seen_donation_rules,
                seen_transforming, seen_defined_stats, seen_graveyard_exiler, seen_graveyard_recovery,
                seen_graveyard_exile_rule, seen_ability_grant_source, seen_opposing_creature_grants, seen_sticker_grant_source, seen_riot_grant,
                seen_blitz_grant, seen_counter_protection, cast_counts, has_ability_grants,
                graveyard_has_cast_triggers, graveyard_has_land_triggers, graveyard_has_life_return, graveyard_trigger_order,
                lands_played_this_turn, lands_played_last_own_turn, play_from_graveyard, protected_until_next_turn,
                life_frozen_until_next_turn, life_frozen_by_permanent, opposing_land_colors, controlled_land_mana_types,
                initiative_effect, dungeons_completed
            ],
            list [
                sticker_sheets, dice_results, die_ignore_choosers, mana_pool, restricted_mana_pool, land_mana_triggers, peeked_top, revealed_bottom,
                commanders, commander_damage, pending_commander_returns, damage_replacement_order, damage_graveyard_exile_order, life_gain_replacement_order, life_loss_replacement_order,
                pending_life_triggers, applicable_spell_costs, named_costs, mana_reservations, graveyard_cast_permissions, explore_replacement_order
            ],
            Cards [library, hand, graveyard, exile, command_zone, attraction_deck, junkyard, sideboard],
            Battlefield [battlefield],
            phased [phased],
        );
    }
}

/// The one-action rollback path owns a full capture and can be restored repeatedly.
pub(super) struct GameSnapshot<'a>(crate::memento::Standalone<Key, Saved<'a>>);
impl<'a> GameSnapshot<'a> {
    pub(super) fn capture(g: &Game<'a>) -> Self {
        let Ok(snapshot) =
            crate::memento::Standalone::try_capture_views::<std::convert::Infallible>(|emit| {
                visit_game(g, emit);
                Ok(())
            });
        Self(snapshot)
    }
    pub(super) fn restore(&self, g: &mut Game<'a>) {
        for node in self.0.nodes().values() {
            node.write(g);
        }
    }
    pub(super) fn capture_bytes(&self) -> usize {
        self.0.capture_bytes()
    }
}

/// A checkpoint belongs to a single live board and its recorder.
pub struct GameCheckpoint<'a> {
    mark: Mark<Key, Saved<'a>>,
}
impl GameCheckpoint<'_> {
    fn delta_bytes(&self) -> usize {
        self.mark.delta_bytes()
    }
    pub fn changed_fields(&self) -> usize {
        self.mark.delta_size()
    }
    pub fn retained_bytes(&self) -> usize {
        self.mark.retained_bytes()
    }
}
pub struct GameHistory<'a> {
    owner: u64,
    epoch: u64,
    recorder: Recorder<Key, Saved<'a>>,
}
impl<'a> Game<'a> {
    pub fn checkpoint_history(&self) -> GameHistory<'a> {
        GameHistory {
            owner: self.board_id.0,
            epoch: self.undo_epoch,
            recorder: Recorder::default(),
        }
    }
}
impl<'a> GameHistory<'a> {
    fn enabled_for(&mut self, g: &Game<'a>) -> bool {
        if self.owner != g.board_id.0 {
            return false;
        }
        if self.epoch != g.undo_epoch {
            self.recorder.reset();
            self.epoch = g.undo_epoch;
        }
        g.undo_enabled
    }
    pub fn capture(&mut self, g: &Game<'a>) -> Option<GameCheckpoint<'a>> {
        if !self.enabled_for(g) {
            return None;
        }
        let Ok(mark) = self
            .recorder
            .try_capture_views::<std::convert::Infallible>(|emit| {
                visit_game(g, emit);
                Ok(())
            });
        Some(GameCheckpoint { mark })
    }
    pub fn restore(&mut self, g: &mut Game<'a>, mark: &GameCheckpoint<'a>) -> bool {
        let ok = self.restore_state(g, mark);
        if ok {
            g.priority_barrier("An action was taken back");
        }
        ok
    }
    fn restore_state(&mut self, g: &mut Game<'a>, mark: &GameCheckpoint<'a>) -> bool {
        if !self.enabled_for(g) {
            return false;
        }
        let Some(nodes) = self.recorder.restore_to(Some(&mark.mark)) else {
            return false;
        };
        for n in nodes.values() {
            n.write(g);
        }
        true
    }
    pub fn detach(&mut self) {
        self.recorder.detach();
    }
    pub fn reset(&mut self) {
        self.recorder.reset();
    }
}
impl Card<'_> {
    pub(super) fn same_checkpoint(&self, other: &Self) -> bool {
        self.same_checkpoint_identity(other) && self == other
    }
    fn same_checkpoint_identity(&self, other: &Self) -> bool {
        self.game_id == other.game_id
            && self.zone_changes == other.zone_changes
            && self
                .transforming
                .as_ref()
                .zip(other.transforming.as_ref())
                .is_none_or(|(a, b)| a.same_snapshot_faces(b))
    }
}
impl InPlay<'_> {
    pub(super) fn same_checkpoint(&self, other: &Self) -> bool {
        self == other
            && self.card.same_checkpoint_identity(&other.card)
            && self
                .graveyard_text
                .as_deref()
                .zip(other.graveyard_text.as_deref())
                .is_none_or(|(a, b)| a.same_checkpoint_identity(b))
            && [
                &self.before_ability_grants,
                &self.before_land_type,
                &self.printed_before_copy,
                &self.before_temporary_copy,
            ]
            .into_iter()
            .zip([
                &other.before_ability_grants,
                &other.before_land_type,
                &other.printed_before_copy,
                &other.before_temporary_copy,
            ])
            .all(|(a, b)| {
                a.as_ref()
                    .zip(b.as_ref())
                    .is_none_or(|(a, b)| a.same_checkpoint_identity(b))
            })
    }
}

#[cfg(test)]
mod tests;
