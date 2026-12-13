package forge.ai.simulation;

import java.util.List;
import java.util.Map;
import java.util.function.Consumer;

import forge.ai.AiCostDecision;
import forge.ai.ComputerUtil;
import forge.ai.ComputerUtilAbility;
import forge.ai.PlayerControllerAi;
import forge.game.Game;
import forge.game.GameEntity;
import forge.game.ability.AbilityKey;
import forge.game.ability.ApiType;
import forge.game.card.Card;
import forge.game.card.CardCollection;
import forge.game.card.CardCollectionView;
import forge.game.card.CounterEnumType;
import forge.game.card.CardZoneTable;
import forge.game.combat.Combat;
import forge.game.combat.CombatUtil;
import forge.game.cost.CostPayment;
import forge.game.cost.CostSacrifice;
import forge.game.cost.PaymentDecision;
import forge.game.keyword.Keyword;
import forge.game.phase.PhaseType;
import forge.game.player.DelayedReveal;
import forge.game.player.Player;
import forge.game.spellability.SpellAbility;
import forge.game.staticability.StaticAbilityMustAttack;
import forge.game.trigger.TriggerType;
import forge.game.trigger.WrappedAbility;
import forge.game.zone.ZoneType;
import forge.util.collect.FCollectionView;

public final class CommanderPairCardsTrace extends SimulationTest {
    private Game fixture(boolean second) {
        Game game = initAndCreateGame();
        game.getPlayers().getFirst().setTeam(0);
        game.getPlayers().getLast().setTeam(1);
        game.getPhaseHandler().devModeSet(PhaseType.MAIN1,
                second ? game.getPlayers().getLast() : game.getPlayers().getFirst(), 1);
        finish(game);
        return game;
    }

    private static void finish(Game game) {
        game.getAction().checkStateEffects(true);
        game.getStack().addAllTriggeredAbilitiesToStack();
    }

    private static void resolve(Game game) {
        if (game.getStack().isEmpty()) throw new AssertionError("expected a stack object");
        game.getStack().resolveStack();
        finish(game);
    }

    private static void play(Player player, SpellAbility ability, Consumer<SpellAbility> choice) {
        ability.setActivatingPlayer(player);
        Game game = player.getGame();
        game.getPhaseHandler().setPriority(player);
        if (!((PlayerControllerAi) player.getController()).playWithRollback(ability, choice)) {
            throw new AssertionError("could not play " + ability);
        }
        finish(game);
    }

    private static SpellAbility ability(Card host, ApiType api) {
        return host.getSpellAbilities().stream().filter(sa -> sa.getApi() == api).findFirst().orElseThrow();
    }

    private static Card find(Player seat, ZoneType zone, String name) {
        return seat.getCardsIn(zone).stream().filter(card -> card.getName().equals(name)).findFirst().orElseThrow();
    }

    private static void mana(Card source, String chosen) {
        mana(source.getManaAbilities().getFirst(), chosen);
    }

    private static void mana(SpellAbility ability, String chosen) {
        Card source = ability.getHostCard();
        Player player = source.getController();
        ability.setActivatingPlayer(player);
        if (chosen != null) ability.getManaPart().setExpressChoice(chosen);
        if (!ComputerUtil.playNoStack(player, ability, player.getGame(), false)) {
            throw new AssertionError("could not produce mana for " + source);
        }
        finish(player.getGame());
    }

    private static List<Card> tokens(Player player, String subtype) {
        return player.getCardsIn(ZoneType.Battlefield).stream()
                .filter(c -> c.isToken() && c.getType().hasSubtype(subtype)).toList();
    }

    private static boolean hasTokenAbility(Card card) {
        return card.getSpellAbilities().stream().anyMatch(sa -> sa.getApi() == ApiType.Token);
    }

    private static void destroy(Game game, Card card) {
        game.copyLastState();
        var changes = new CardZoneTable(game.getLastStateBattlefield(), game.getLastStateGraveyard());
        var params = AbilityKey.newMap();
        AbilityKey.addCardZoneTableParams(params, changes);
        if (!game.getAction().destroy(card, null, false, params)) throw new AssertionError(card);
        changes.triggerChangesZoneAll(game, null);
        finish(game);
    }

    private static void advance(Game game, PhaseType phase) {
        if (!game.getPhaseHandler().devAdvanceToPhase(phase, null)) throw new AssertionError(phase);
        finish(game);
    }

    private static void loseLife(Player player) {
        Game game = player.getGame();
        int lost = player.loseLife(1, false, false, null);
        if (lost != 1) throw new AssertionError("expected one life lost");
        game.getTriggerHandler().runTrigger(TriggerType.LifeLostAll, AbilityKey.mapFromPIMap(Map.of(player, lost)), false);
        finish(game);
    }

    private static void nextUpkeep(Game game) {
        var phase = game.getPhaseHandler();
        Player previous = phase.getPlayerTurn();
        phase.devModeSet(PhaseType.END_OF_TURN, previous, phase.getTurn());
        if (!phase.devAdvanceThroughTurnEnd(PhaseType.UPKEEP, () -> {
            while (!game.getStack().isEmpty()) resolve(game);
        })) throw new AssertionError("could not start the next turn");
        finish(game);
        if (phase.getPlayerTurn() == previous) throw new AssertionError("expected the opponent's turn");
    }

    private void sandsTogglesTaps() {
        Game game = fixture(true);
        Player p = game.getPlayers().getFirst(), q = game.getPlayers().getLast();
        Card sands = addCard("Sands of Time", q);
        Card land = addCard("Island", p), thopter = addCard("Ornithopter", p);
        Card bear = addCard("Grizzly Bears", p), anthem = addCard("Glorious Anthem", p);
        land.setTapped(true);
        thopter.setTapped(true);
        finish(game);
        nextUpkeep(game);
        boolean skipped = land.isTapped() && thopter.isTapped() && !bear.isTapped();
        destroy(game, sands);
        resolve(game);
        System.out.printf("TRACE commander-pairs|sands-toggle|skipped|%b|land|%b|artifact-creature|%b|bear|%b|enchantment|%b%n",
                skipped, land.isTapped(), thopter.isTapped(), bear.isTapped(), anthem.isTapped());
    }

    private void tawnosCopiesSands() {
        Game game = fixture(false);
        Player p = game.getPlayers().getFirst(), q = game.getPlayers().getLast();
        Card tawnos = addCard("Tawnos, Urza's Apprentice", p);
        tawnos.setSickness(true);
        addCard("Sands of Time", p);
        addCard("Island", p);
        addCard("Mountain", p);
        Card land = addCard("Forest", q), bear = addCard("Grizzly Bears", q);
        land.setTapped(true);
        finish(game);
        nextUpkeep(game);
        SpellAbility original = game.getStack().peekAbility();
        play(p, ability(tawnos, ApiType.CopySpellAbility), sa -> sa.getTargets().add(original));
        resolve(game);
        boolean triggered = game.getStack().peekAbility().isTrigger();
        resolve(game);
        if (land.isTapped() || !bear.isTapped()) throw new AssertionError("the copy did not toggle the upkeep player's permanents");
        resolve(game);
        System.out.printf("TRACE commander-pairs|tawnos-sands|triggered|%b|affected-land|%b|affected-bear|%b|tawnos-tapped|%b%n",
                triggered, land.isTapped(), bear.isTapped(), tawnos.isTapped());
    }

    private void tawnosRetargetsBallista() {
        Game game = fixture(false);
        Player p = game.getPlayers().getFirst(), q = game.getPlayers().getLast();
        p.setLife(19, null);
        q.setLife(19, null);
        Card tawnos = addCard("Tawnos, Urza's Apprentice", p), ballista = addCard("Walking Ballista", p);
        ballista.setCounters(CounterEnumType.P1P1, 1);
        addCard("Island", p);
        addCard("Mountain", p);
        finish(game);
        play(p, ability(ballista, ApiType.DealDamage), sa -> sa.getTargets().add(q));
        SpellAbility original = game.getStack().peekAbility();
        play(p, ability(tawnos, ApiType.CopySpellAbility), sa -> sa.getTargets().add(original));
        p.runWithController(() -> resolve(game), new PlayerControllerAi(game, p, p.getLobbyPlayer()) {
            @Override public void orderAndPlaySimultaneousSa(List<SpellAbility> abilities) {
                for (SpellAbility copy : abilities) {
                    if (copy.isCopied() && copy.isMayChooseNewTargets() && copy.getApi() == ApiType.DealDamage) {
                        copy.getTargets().clear();
                        copy.getTargets().add(p);
                        game.getStack().add(copy);
                    } else {
                        super.orderAndPlaySimultaneousSa(List.of(copy));
                    }
                }
            }
        });
        String kind = game.getStack().peekAbility().isActivatedAbility() ? "activated" : "other";
        resolve(game);
        resolve(game);
        System.out.printf("TRACE commander-pairs|tawnos-ballista|source-died|%b|copy-kind|%s|one|%d|two|%d%n",
                p.getCardsIn(ZoneType.Graveyard).stream().anyMatch(c -> c.getName().equals("Walking Ballista")),
                kind, p.getLife(), q.getLife());
    }

    private static void setDonationTargets(SpellAbility ability, Player recipient, Card gift) {
        ability.getTargets().clear();
        ability.getTargets().add(recipient);
        ability.getSubAbility().getTargets().clear();
        if (gift != null) ability.getSubAbility().getTargets().add(gift);
    }

    private static void announceDonation(Game game, Player owner, Player recipient, Card gift) {
        owner.runWithController(() -> advance(game, PhaseType.END_OF_TURN),
                new PlayerControllerAi(game, owner, owner.getLobbyPlayer()) {
                    @Override public void orderAndPlaySimultaneousSa(List<SpellAbility> abilities) {
                        for (var sa : orderSimultaneousSa(abilities)) {
                            if (sa instanceof WrappedAbility wrapper && sa.getHostCard().getName().equals("Jon Irenicus, Shattered One")) {
                                setDonationTargets(wrapper.getWrappedAbility(), recipient, gift);
                                ComputerUtil.playStack(wrapper, owner, game);
                            } else {
                                super.orderAndPlaySimultaneousSa(List.of(sa));
                            }
                        }
                    }
                });
    }

    private void jonDonation(boolean decline) {
        Game game = fixture(false);
        Player p = game.getPlayers().getFirst(), q = game.getPlayers().getLast();
        addCardToZone("Forest", p, ZoneType.Library);
        addCard("Jon Irenicus, Shattered One", p);
        Card bear = addCard("Grizzly Bears", p);
        Card altar = addCard("Ashnod's Altar", q);
        finish(game);
        announceDonation(game, p, q, decline ? null : bear);
        resolve(game);
        if (decline) {
            System.out.printf("TRACE commander-pairs|jon-optional-donation|retained|%b|counters|%d%n",
                    bear.getController() == p, bear.getCounters(CounterEnumType.P1P1));
            return;
        }
        Card gift = find(q, ZoneType.Battlefield, "Grizzly Bears");
        SpellAbility sacrifice = altar.getManaAbilities().getFirst();
        sacrifice.setActivatingPlayer(q);
        System.out.printf("TRACE commander-pairs|jon-donation|counters|%d|tapped|%b|goaded|%b|sacrifice|%b%n",
                gift.getCounters(CounterEnumType.P1P1), gift.isTapped(), gift.isGoadedBy(p),
                gift.canBeSacrificedBy(sacrifice, false));
        nextUpkeep(game);
        game.getPhaseHandler().devModeSet(PhaseType.MAIN1, q, game.getPhaseHandler().getTurn());
        var requirement = new Combat(q).getAttackConstraints().getRequirements().get(gift);
        boolean forced = requirement != null && requirement.hasRequirement();
        q.runWithController(() -> advance(game, PhaseType.COMBAT_DECLARE_ATTACKERS),
                new PlayerControllerAi(game, q, q.getLobbyPlayer()) {
                    @Override public void declareAttackers(Player who, Combat combat) {
                        combat.addAttacker(gift, p);
                    }
                });
        resolve(game);
        System.out.printf("TRACE commander-pairs|jon-donated-attack|forced|%b|owner-draw|%d%n",
                forced, p.getCardsIn(ZoneType.Hand).size());
    }

    private void jonSacrificeLayer() {
        Game game = fixture(false);
        Player p = game.getPlayers().getFirst(), q = game.getPlayers().getLast();
        addCard("Jon Irenicus, Shattered One", p);
        Card bear = addCard("Grizzly Bears", p);
        Card altar = addCard("Ashnod's Altar", q);
        addCard("Island", q);
        addCard("Island", q);
        finish(game);
        announceDonation(game, p, q, bear);
        resolve(game);
        Card gift = find(q, ZoneType.Battlefield, "Grizzly Bears");
        SpellAbility sacrifice = altar.getManaAbilities().getFirst();
        sacrifice.setActivatingPlayer(q);
        boolean before = gift.canBeSacrificedBy(sacrifice, false);
        play(q, addCardToZone("Dress Down", q, ZoneType.Hand).getFirstSpellAbility(), null);
        resolve(game);
        System.out.printf("TRACE commander-pairs|jon-sacrifice-layer|before|%b|after|%b|goaded|%b%n",
                before, gift.canBeSacrificedBy(sacrifice, false), gift.isGoadedBy(p));
    }

    private void jonStateLoop() {
        Game game = fixture(false);
        Player p = game.getPlayers().getFirst(), q = game.getPlayers().getLast();
        addCard("Island", p);
        addCard("Jon Irenicus, Shattered One", p);
        Card serpent = addCard("Marjhan", p);
        finish(game);
        announceDonation(game, p, q, serpent);
        resolve(game);
        int resolutions = 0;
        while (!game.isGameOver() && !game.getStack().isEmpty() && resolutions < 65) {
            resolve(game);
            resolutions++;
        }
        System.out.printf("TRACE commander-pairs|jon-state-loop|draw|%b|resolutions|%d|gift|%b%n",
                game.isGameOver() && game.getOutcome().isDraw(), resolutions, serpent.getController() == q);
    }

    private void marjhanState() {
        Game game = fixture(false);
        Player p = game.getPlayers().getFirst(), q = game.getPlayers().getLast();
        addCard("Island", q);
        addCard("Marjhan", p);
        finish(game);
        finish(game);
        int initial = game.getStack().size();
        SpellAbility trigger = game.getStack().peekAbility();
        play(q, addCardToZone("Stifle", q, ZoneType.Hand).getFirstSpellAbility(), sa -> sa.getTargets().add(trigger));
        resolve(game);
        int retriggers = game.getStack().size();
        resolve(game);
        System.out.printf("TRACE commander-pairs|marjhan-state|initial|%d|retriggers|%d|sacrificed|%b%n",
                initial, retriggers, p.getCardsIn(ZoneType.Graveyard).stream().anyMatch(c -> c.getName().equals("Marjhan")));
    }

    private void marjhanFetchedIsland() {
        Game game = fixture(false);
        Player p = game.getPlayers().getFirst();
        addCardToZone("Island", p, ZoneType.Library);
        Card fetch = addCard("Flooded Strand", p), serpent = addCard("Marjhan", p);
        finish(game);
        play(p, ability(fetch, ApiType.ChangeZone), null);
        resolve(game);
        resolve(game);
        System.out.printf("TRACE commander-pairs|marjhan-fetched-island|island|%b|sacrificed|%b%n",
                p.getCardsIn(ZoneType.Battlefield).stream().anyMatch(c -> c.getName().equals("Island")),
                serpent.isInZone(ZoneType.Graveyard));
    }

    private void stateSacrificePresence(String name, String required) {
        Game game = fixture(false);
        Player p = game.getPlayers().getFirst(), q = game.getPlayers().getLast();
        Card support = addCard(required, p);
        addCard(required, q);
        Card creature = addCard(name, p);
        finish(game);
        if (!game.getStack().isEmpty()) throw new AssertionError("the supporting permanent is present");
        destroy(game, support);
        int pending = game.getStack().size();
        resolve(game);
        System.out.printf("TRACE commander-pairs|state-sacrifice-presence|%s|pending|%d|sacrificed|%b%n",
                name, pending, creature.isInZone(ZoneType.Graveyard));
    }

    private void marjhanUntapAndAttack() {
        Game game = fixture(false);
        Player p = game.getPlayers().getFirst(), q = game.getPlayers().getLast();
        addCard("Island", p);
        addCard("Island", p);
        Card bear = addCard("Grizzly Bears", p), serpent = addCard("Marjhan", p);
        serpent.setTapped(true);
        finish(game);
        SpellAbility untap = ability(serpent, ApiType.Untap);
        untap.setActivatingPlayer(p);
        if (untap.canPlay()) throw new AssertionError("untap was playable in the main phase");
        nextUpkeep(game);
        if (untap.canPlay()) throw new AssertionError("untap was playable in the opponent's upkeep");
        nextUpkeep(game);
        boolean ordinary = !serpent.isTapped();
        game.getPhaseHandler().setPriority(p);
        if (!untap.canPlay() || !untap.checkRestrictions(p)) throw new AssertionError("untap unavailable in own upkeep");
        game.getStack().freezeStack(untap);
        var choice = new AiCostDecision(p, untap, false) {
            @Override public PaymentDecision visit(CostSacrifice cost) {
                return PaymentDecision.card(bear);
            }
        };
        if (!new CostPayment(untap.getPayCosts(), untap).payComputerCosts(choice)) {
            throw new AssertionError("could not pay for Marjhan's untap");
        }
        game.getStack().addAndUnfreeze(untap);
        finish(game);
        if (!serpent.isTapped()) throw new AssertionError("untapped before the ability resolved");
        resolve(game);
        System.out.printf("TRACE commander-pairs|marjhan-untap|ordinary|%b|sacrifice|%b|ability|%b%n",
                ordinary, bear.isInZone(ZoneType.Graveyard), !serpent.isTapped());

        game.getPhaseHandler().devModeSet(PhaseType.MAIN1, p, game.getPhaseHandler().getTurn());
        advance(game, PhaseType.COMBAT_BEGIN);
        boolean canAttackWithoutIsland = CombatUtil.canAttack(serpent, q);
        addCard("Volcanic Island", q);
        finish(game);
        System.out.printf("TRACE commander-pairs|marjhan-attack|no-island|%b|nonbasic-island|%b%n",
                canAttackWithoutIsland, CombatUtil.canAttack(serpent, q));
    }

    private record SerpentDamage(int damage, int power) {}

    private SerpentDamage marjhanDamage(boolean loseTarget) {
        Game game = fixture(true);
        Player p = game.getPlayers().getFirst(), q = game.getPlayers().getLast();
        addCard("Island", p);
        addCard("Island", p);
        Card serpent = addCard("Marjhan", p);
        Card bear = addCard("Grizzly Bears", q), flier = addCard("Wind Drake", q);
        Card unicorn = addCard("Pearled Unicorn", q);
        bear.setSickness(false);
        flier.setSickness(false);
        unicorn.setSickness(false);
        finish(game);
        q.runWithController(() -> advance(game, PhaseType.COMBAT_DECLARE_ATTACKERS),
                new PlayerControllerAi(game, q, q.getLobbyPlayer()) {
                    @Override public void declareAttackers(Player who, Combat combat) {
                        combat.addAttacker(bear, p);
                        combat.addAttacker(flier, p);
                    }
                });
        SpellAbility damage = ability(serpent, ApiType.DealDamage);
        damage.setActivatingPlayer(p);
        if (damage.canTarget(flier) || damage.canTarget(unicorn)) throw new AssertionError("illegal Marjhan target");
        play(p, damage, sa -> sa.getTargets().add(bear));
        if (serpent.getNetPower() != 8) throw new AssertionError("unexpected power before resolution");
        if (loseTarget) {
            game.getAction().moveToHand(bear, null);
            finish(game);
        }
        resolve(game);
        return new SerpentDamage(bear.getDamage(), serpent.getNetPower());
    }

    private void howlsquadMantle() {
        Game game = fixture(false);
        Player p = game.getPlayers().getFirst(), q = game.getPlayers().getLast();
        Card heavy = addCard("Howlsquad Heavy", p), mantle = addCard("Umbral Mantle", p);
        addCard("Goblin Piker", p);
        addCard("Grizzly Bears", p);
        finish(game);
        System.out.printf("TRACE commander-pairs|howlsquad-start|speed|%d|stack|%d|mana|%b%n",
                p.getSpeed(), game.getStack().size(), !heavy.getManaAbilities().isEmpty());

        nextUpkeep(game);
        loseLife(q);
        if (!game.getStack().isEmpty()) throw new AssertionError("speed on the opponent's turn");
        nextUpkeep(game);
        loseLife(p);
        if (!game.getStack().isEmpty()) throw new AssertionError("speed on own life loss");
        loseLife(q);
        loseLife(q);
        int pending = game.getStack().size();
        if (p.getSpeed() != 1 || pending != 1) throw new AssertionError("expected one waiting speed trigger");
        resolve(game);
        loseLife(q);
        System.out.printf("TRACE commander-pairs|howlsquad-speed|pending|%d|resolved|%d|repeat|%d%n",
                pending, p.getSpeed(), game.getStack().size());

        for (int speed = 3; speed <= 4; speed++) {
            nextUpkeep(game);
            nextUpkeep(game);
            loseLife(q);
            resolve(game);
            if (p.getSpeed() != speed) throw new AssertionError("speed did not increase");
        }
        nextUpkeep(game);
        nextUpkeep(game);
        loseLife(q);
        System.out.printf("TRACE commander-pairs|howlsquad-max|speed|%d|new-turn-trigger|%d%n",
                p.getSpeed(), game.getStack().size());

        game.getPhaseHandler().devModeSet(PhaseType.MAIN1, p, game.getPhaseHandler().getTurn());
        play(p, ability(mantle, ApiType.Attach), sa -> sa.getTargets().add(heavy));
        resolve(game);
        advance(game, PhaseType.COMBAT_BEGIN);
        resolve(game);
        var goblins = tokens(p, "Goblin");
        Card token = goblins.getFirst();
        boolean mustAttack = StaticAbilityMustAttack.entitiesMustAttack(token).contains(token);
        System.out.printf("TRACE commander-pairs|howlsquad-token|count|%d|haste|%b|must-attack|%b%n",
                goblins.size(), token.hasKeyword(Keyword.HASTE), mustAttack);

        mana(heavy, null);
        int produced = p.getManaPool().totalMana();
        play(p, ability(heavy, ApiType.Pump), null);
        System.out.printf("TRACE commander-pairs|umbral-payment|produced|%d|remaining|%d|tapped|%b|power|%d%n",
                produced, p.getManaPool().totalMana(), heavy.isTapped(), heavy.getNetPower());
        destroy(game, mantle);
        resolve(game);
        boolean grant = heavy.getSpellAbilities().stream().anyMatch(sa -> sa.getApi() == ApiType.Pump);
        System.out.printf("TRACE commander-pairs|umbral-pump|power|%d|toughness|%d|grant|%b%n",
                heavy.getNetPower(), heavy.getNetToughness(), grant);

        advance(game, PhaseType.MAIN2);
        System.out.printf("TRACE commander-pairs|howlsquad-end-combat|must-attack|%b%n",
                StaticAbilityMustAttack.entitiesMustAttack(token).contains(token));
    }

    private void counterSpeed() {
        Game game = fixture(false);
        Player p = game.getPlayers().getFirst(), q = game.getPlayers().getLast();
        Card heavy = addCard("Howlsquad Heavy", p);
        addCard("Island", q);
        finish(game);
        destroy(game, heavy);
        loseLife(q);
        SpellAbility trigger = game.getStack().peekAbility();
        Card stifle = addCardToZone("Stifle", q, ZoneType.Hand);
        play(q, stifle.getFirstSpellAbility(), sa -> sa.getTargets().add(trigger));
        resolve(game);
        loseLife(q);
        int pending = game.getStack().size();
        int countered = p.getSpeed();
        nextUpkeep(game);
        nextUpkeep(game);
        loseLife(q);
        resolve(game);
        System.out.printf("TRACE commander-pairs|counter-speed|speed|%d|repeat|%d|next|%d%n",
                countered, pending, p.getSpeed());
    }

    private void fixedSpeedMana() {
        Game game = fixture(false);
        Player p = game.getPlayers().getFirst(), q = game.getPlayers().getLast();
        Card raceway = addCard("Muraganda Raceway", p), catalyzer = addCard("Endrider Catalyzer", p);
        finish(game);
        if (raceway.getManaAbilities().size() != 1 || !catalyzer.getManaAbilities().isEmpty()) {
            throw new AssertionError("max speed mana is already available");
        }
        mana(raceway, null);
        int before = p.getManaPool().totalMana();
        for (int speed = 2; speed <= 4; speed++) {
            nextUpkeep(game);
            nextUpkeep(game);
            loseLife(q);
            resolve(game);
        }
        SpellAbility batch = raceway.getManaAbilities().stream()
                .filter(sa -> "Max speed —".equals(sa.getParam("PrecostDesc"))).findFirst().orElseThrow();
        mana(batch, null);
        int colorless = p.getManaPool().totalMana();
        mana(catalyzer, null);
        System.out.printf("TRACE commander-pairs|max-speed-fixed-mana|before|%d|colorless|%d|red|%d%n",
                before, colorless, p.getManaPool().totalMana() - colorless);
    }

    private void tradewind() {
        Game game = fixture(false);
        Player p = game.getPlayers().getFirst(), q = game.getPlayers().getLast();
        Card rider = addCard("Tradewind Rider", p);
        Card ready = addCard("Grizzly Bears", p), sick = addCard("Pearled Unicorn", p);
        rider.setSickness(false);
        ready.setSickness(false);
        sick.setSickness(true);
        Card target = addCard("Grizzly Bears", q);
        play(p, ability(rider, ApiType.ChangeZone), sa -> sa.getTargets().add(target));
        if (!target.isInPlay()) throw new AssertionError("bounce before resolution");
        resolve(game);
        System.out.printf("TRACE commander-pairs|tradewind|rider|%b|ready|%b|sick|%b|bounced|%b%n",
                rider.isTapped(), ready.isTapped(), sick.isTapped(),
                q.getCardsIn(ZoneType.Hand).stream().anyMatch(c -> c.getName().equals("Grizzly Bears")));
    }

    private void hazel() {
        Game game = fixture(false);
        Player p = game.getPlayers().getFirst(), q = game.getPlayers().getLast();
        Card donor = addCardToZone("Llanowar Elves", q, ZoneType.Graveyard);
        addCards("Swamp", 4, p);
        play(p, addCardToZone("Hazel's Brewmaster", p, ZoneType.Hand).getFirstSpellAbility(), null);
        resolve(game);
        SpellAbility entry = game.getStack().peekAbility();
        entry.getTargets().clear();
        entry.getTargets().add(donor);
        resolve(game);
        Card first = tokens(p, "Food").getFirst();
        mana(first, "G");
        System.out.printf("TRACE commander-pairs|hazel-entry|food|%d|exiled|%b|green|%d%n",
                tokens(p, "Food").size(),
                q.getCardsIn(ZoneType.Exile).stream().anyMatch(c -> c.getName().equals("Llanowar Elves")),
                p.getManaPool().totalMana());

        Card host = find(p, ZoneType.Battlefield, "Hazel's Brewmaster");
        host.setSickness(false);
        p.runWithController(() -> advance(game, PhaseType.COMBAT_DECLARE_ATTACKERS),
                new PlayerControllerAi(game, p, p.getLobbyPlayer()) {
                    @Override
                    public void declareAttackers(Player who, Combat combat) {
                        combat.addAttacker(host, q);
                    }
                });
        resolve(game);
        game.getAction().moveToHand(host, null);
        finish(game);
        var food = tokens(p, "Food");
        System.out.printf("TRACE commander-pairs|hazel-attack|food|%d|grant-after-leaving|%b%n",
                food.size(), !food.getLast().getManaAbilities().isEmpty());
    }

    private record RevelResult(int ownDeaths, int opposingDeaths, boolean nineTrigger, boolean win) {}

    private RevelResult revel(boolean interrupt) {
        Game game = fixture(false);
        Player p = game.getPlayers().getFirst(), q = game.getPlayers().getLast();
        Card stash = addCard("Bootleggers' Stash", p);
        addCard("Revel in Riches", p);
        Card bear = addCard("Grizzly Bears", p), enemy = addCard("Grizzly Bears", q);
        Card unicorn = addCard("Pearled Unicorn", q);
        Card opponentLand = addCard("Forest", q);
        for (int i = 0; i < 8; i++) {
            Card land = addCard("Forest", p);
            finish(game);
            play(p, ability(land, ApiType.Token), null);
            resolve(game);
        }
        Card spareLand = addCard("Forest", p);
        finish(game);
        boolean opposingGrant = hasTokenAbility(opponentLand);
        game.getAction().moveToHand(stash, null);
        finish(game);
        mana(spareLand, null);
        if (!interrupt) {
            System.out.printf("TRACE commander-pairs|stash|treasure|%d|opposing-grant|%b|grant-after-leaving|%b|green|%d%n",
                    tokens(p, "Treasure").size(), opposingGrant, hasTokenAbility(spareLand), p.getManaPool().totalMana());
        }

        destroy(game, bear);
        int ownDeaths = game.getStack().size();
        destroy(game, enemy);
        resolve(game);
        game.getPhaseHandler().devModeSet(PhaseType.UNTAP, p, 2);
        advance(game, PhaseType.UPKEEP);
        boolean nineTrigger = !game.getStack().isEmpty();
        game.getPhaseHandler().devModeSet(PhaseType.MAIN1, p, 2);
        destroy(game, unicorn);
        resolve(game);
        var treasure = tokens(p, "Treasure");
        game.getPhaseHandler().devModeSet(PhaseType.UNTAP, p, 3);
        advance(game, PhaseType.UPKEEP);
        if (interrupt) destroy(game, treasure.getFirst());
        resolve(game);
        return new RevelResult(ownDeaths, treasure.size() - 8, nineTrigger, p.hasWon());
    }

    private void revelSweep() {
        Game game = fixture(false);
        Player p = game.getPlayers().getFirst(), q = game.getPlayers().getLast();
        addCard("Revel in Riches", p);
        addCard("Grizzly Bears", p);
        addCard("Grizzly Bears", q);
        addCard("Pearled Unicorn", q);
        addCards("Plains", 6, p);
        play(p, addCardToZone("Planar Cleansing", p, ZoneType.Hand).getFirstSpellAbility(), null);
        resolve(game);
        int queued = game.getStack().size();
        while (!game.getStack().isEmpty()) resolve(game);
        System.out.printf("TRACE commander-pairs|revel-sweep|triggers|%d|treasure|%d%n",
                queued, tokens(p, "Treasure").size());
    }

    private void scalelord() {
        Game game = fixture(false);
        Player p = game.getPlayers().getFirst();
        Card original = addCard("Enduring Scalelord", p);
        original.setCounters(CounterEnumType.P1P1, 2);
        addCard("Hardened Scales", p);
        addCard("Forest", p);
        addCard("Island", p);
        addCards("Wastes", 5, p);
        SpellAbility ability = addCardToZone("Altered Ego", p, ZoneType.Hand).getFirstSpellAbility();
        ability.setXManaCostPaid(3);
        play(p, ability, cast -> cast.setXManaCostPaid(3));
        resolve(game);
        Card copy = p.getCardsIn(ZoneType.Battlefield).stream()
                .filter(c -> c.getId() != original.getId() && c.getName().equals("Enduring Scalelord"))
                .findFirst().orElseThrow();
        System.out.printf("TRACE commander-pairs|altered-ego|copied|%b|original|%d|copy-counters|%d|triggers|%d%n",
                copy.isCloned(), original.getCounters(CounterEnumType.P1P1), copy.getCounters(CounterEnumType.P1P1),
                game.getStack().size());

        p.runWithController(() -> {
            resolve(game);
            resolve(game);
            resolve(game);
        }, new PlayerControllerAi(game, p, p.getLobbyPlayer()) {
            private int confirmations;

            @Override
            public boolean confirmTrigger(WrappedAbility ability) {
                return confirmations++ < 2;
            }
        });
        System.out.printf("TRACE commander-pairs|scalelord-chain|original|%d|copy|%d|pending|%d%n",
                original.getCounters(CounterEnumType.P1P1), copy.getCounters(CounterEnumType.P1P1), game.getStack().size());
    }

    private void scalelordBatch() {
        Game game = fixture(false);
        Player p = game.getPlayers().getFirst();
        Card bill = addCard("Bristly Bill, Spine Sower", p);
        bill.setCounters(CounterEnumType.P1P1, 1);
        Card horse = addCard("Workhorse", p);
        horse.setCounters(CounterEnumType.P1P1, 4);
        Card dragon = addCard("Enduring Scalelord", p);
        addCards("Forest", 5, p);
        play(p, ability(bill, ApiType.MultiplyCounter), null);
        resolve(game);
        int queued = game.getStack().size();
        int[] accepted = {0};
        p.runWithController(() -> {
            resolve(game);
            resolve(game);
        }, new PlayerControllerAi(game, p, p.getLobbyPlayer()) {
            private int confirmations;

            @Override
            public boolean confirmTrigger(WrappedAbility ability) {
                if (confirmations++ == 0) return false;
                accepted[0]++;
                return true;
            }
        });
        System.out.printf("TRACE commander-pairs|scalelord-batch|triggers|%d|accepted|%d|counters|%d%n",
                queued, accepted[0], dragon.getCounters(CounterEnumType.P1P1));
    }

    private void caseyTerror(boolean frozen) {
        Game game = fixture(false);
        Player p = game.getPlayers().getFirst(), q = game.getPlayers().getLast();
        q.setLife(6, null);
        Card casey = addCard("Casey Jones, Back Alley Brute", p);
        Card terror = addCard("The Red Terror", p);
        Card bear = addCard("Grizzly Bears", p);
        addCard("Hardened Scales", p);
        casey.setSickness(false);
        bear.setSickness(false);
        finish(game);
        p.runWithController(() -> advance(game, PhaseType.COMBAT_DECLARE_ATTACKERS),
                new PlayerControllerAi(game, p, p.getLobbyPlayer()) {
                    @Override
                    public void declareAttackers(Player who, Combat combat) {
                        combat.addAttacker(casey, q);
                        combat.addAttacker(bear, q);
                    }
                });
        SpellAbility counter = game.getStack().peekAbility();
        counter.getTargets().clear();
        counter.getTargets().add(bear);
        resolve(game);
        if (frozen) {
            addCard("Platinum Emperion", q);
            finish(game);
            for (int i = 0; i < 110 && !game.getStack().isEmpty() && !game.isGameOver(); i++) resolve(game);
            System.out.printf("TRACE commander-pairs|casey-terror-frozen-life|life|%d|draw|%b%n",
                    q.getLife(), game.getOutcome() != null && game.getOutcome().isDraw());
            return;
        }
        resolve(game);
        resolve(game);
        System.out.printf("TRACE commander-pairs|casey-terror|attacker|%d|life|%d|terror|%d|next|%d%n",
                bear.getCounters(CounterEnumType.P1P1), q.getLife(), terror.getCounters(CounterEnumType.P1P1),
                game.getStack().size());
        for (int i = 0; i < 8 && !game.getStack().isEmpty() && !game.isGameOver(); i++) resolve(game);
        System.out.printf("TRACE commander-pairs|casey-terror-lethal|life|%d|terror|%d|win|%b%n",
                q.getLife(), terror.getCounters(CounterEnumType.P1P1), p.hasWon());
    }

    private void terrorSweep() {
        Game game = fixture(false);
        Player p = game.getPlayers().getFirst(), q = game.getPlayers().getLast();
        Card terror = addCard("The Red Terror", p);
        addCards("Mountain", 2, p);
        addCard("Grizzly Bears", q);
        addCard("Pearled Unicorn", q);
        play(p, addCardToZone("Pyroclasm", p, ZoneType.Hand).getFirstSpellAbility(), null);
        resolve(game);
        int triggers = game.getStack().size();
        while (!game.getStack().isEmpty()) resolve(game);
        System.out.printf("TRACE commander-pairs|terror-sweep|deaths|%d|triggers|%d|counters|%d%n",
                q.getCardsIn(ZoneType.Graveyard).size(), triggers, terror.getCounters(CounterEnumType.P1P1));
    }

    private void caseyOpposingCounter() {
        Game game = fixture(true);
        Player p = game.getPlayers().getFirst(), q = game.getPlayers().getLast();
        addCard("Casey Jones, Back Alley Brute", p);
        Card bear = addCard("Grizzly Bears", p);
        addCard("Forest", q);
        play(q, addCardToZone("Battlegrowth", q, ZoneType.Hand).getFirstSpellAbility(), sa -> sa.getTargets().add(bear));
        resolve(game);
        System.out.printf("TRACE commander-pairs|casey-opposing-counter|counters|%d|triggers|%d%n",
                bear.getCounters(CounterEnumType.P1P1), game.getStack().size());
    }

    private int torgaarLife(boolean decline) {
        Game game = fixture(false);
        Player p = game.getPlayers().getFirst(), q = game.getPlayers().getLast();
        q.setStartingLife(41);
        q.setLife(33, null);
        addCards("Swamp", 4, p);
        addCards("Grizzly Bears", 2, p);
        SpellAbility cast = addCardToZone("Torgaar, Famine Incarnate", p, ZoneType.Hand).getFirstSpellAbility();
        cast.setXManaCostPaid(2);
        play(p, cast, sa -> sa.setXManaCostPaid(2));
        if (!decline) {
            long spent = p.getCardsIn(ZoneType.Battlefield).stream().filter(Card::isTapped).count();
            System.out.printf("TRACE commander-pairs|torgaar-cost|spent|%d|sacrificed|%d|x|%d%n",
                    spent, p.getCardsIn(ZoneType.Graveyard).size(), game.getStack().peekAbility().getXManaCostPaid());
        }
        resolve(game);
        SpellAbility life = game.getStack().peekAbility();
        life.getTargets().clear();
        if (!decline) life.getTargets().add(q);
        resolve(game);
        return q.getLife();
    }

    private void torgaarBloodletter() {
        Game game = fixture(false);
        Player p = game.getPlayers().getFirst(), q = game.getPlayers().getLast();
        q.setStartingLife(41);
        q.setLife(41, null);
        addCard("Bloodletter of Aclazotz", p);
        addCards("Swamp", 8, p);
        SpellAbility cast = addCardToZone("Torgaar, Famine Incarnate", p, ZoneType.Hand).getFirstSpellAbility();
        cast.setXManaCostPaid(0);
        play(p, cast, sa -> sa.setXManaCostPaid(0));
        resolve(game);
        SpellAbility life = game.getStack().peekAbility();
        life.getTargets().clear();
        life.getTargets().add(q);
        resolve(game);
        System.out.printf("TRACE commander-pairs|torgaar-bloodletter|starting|%d|life|%d|win|%b%n",
                q.getStartingLife(), q.getLife(), p.hasWon());
    }

    private void ghiredLegionnaire() {
        Game game = fixture(false);
        Player p = game.getPlayers().getFirst(), q = game.getPlayers().getLast();
        Card ghired = addCard("Ghired, Mirror of the Wilds", p);
        Card legionnaire = addCard("Sunstrike Legionnaire", p);
        legionnaire.setSickness(false);
        Card bear = addCard("Grizzly Bears", q), angel = addCard("Serra Angel", q);
        addCards("Plains", 2, p);
        addCards("Plains", 2, q);
        addCards("Forest", 2, p);
        finish(game);
        SpellAbility tap = ability(legionnaire, ApiType.Tap);
        tap.setActivatingPlayer(p);
        boolean canTapAngel = tap.canTarget(angel);
        play(p, tap, sa -> sa.getTargets().add(bear));
        resolve(game);
        System.out.printf("TRACE commander-pairs|sunstrike-tap|bear|%b|angel-target|%b%n", bear.isTapped(), canTapAngel);

        play(q, addCardToZone("Raise the Alarm", q, ZoneType.Hand).getFirstSpellAbility(), null);
        resolve(game);
        int triggers = game.getStack().size();
        while (!game.getStack().isEmpty()) resolve(game);
        var enemySoldiers = tokens(q, "Soldier");
        SpellAbility copy = ability(legionnaire, ApiType.CopyPermanent);
        copy.setActivatingPlayer(p);
        System.out.printf("TRACE commander-pairs|sunstrike-entry|opposing-tokens|%d|triggers|%d|tapped|%b|enemy-copy-target|%b%n",
                enemySoldiers.size(), triggers, legionnaire.isTapped(), copy.canTarget(enemySoldiers.getFirst()));

        play(p, addCardToZone("Raise the Alarm", p, ZoneType.Hand).getFirstSpellAbility(), null);
        while (!game.getStack().isEmpty()) resolve(game);
        Card soldier = tokens(p, "Soldier").getFirst();
        play(p, addCardToZone("Battlegrowth", p, ZoneType.Hand).getFirstSpellAbility(), sa -> sa.getTargets().add(soldier));
        resolve(game);
        play(p, ability(legionnaire, ApiType.CopyPermanent), sa -> sa.getTargets().add(soldier));
        resolve(game);
        resolve(game);
        var soldiers = tokens(p, "Soldier");
        Card tokenCopy = soldiers.getLast();
        System.out.printf("TRACE commander-pairs|ghired-copy|soldiers|%d|counters|%d|haste|%b|legionnaire-tapped|%b%n",
                soldiers.size(), tokenCopy.getCounters(CounterEnumType.P1P1), tokenCopy.hasKeyword(Keyword.HASTE), legionnaire.isTapped());

        play(p, ability(legionnaire, ApiType.Tap), sa -> sa.getTargets().add(bear));
        resolve(game);
        var phase = game.getPhaseHandler();
        phase.devModeSet(PhaseType.END_OF_TURN, q, 2);
        if (!phase.devAdvanceThroughTurnEnd(PhaseType.UPKEEP, () -> {
            while (!game.getStack().isEmpty()) resolve(game);
        })) throw new AssertionError("could not start the next turn");
        finish(game);
        SpellAbility ghiredCopy = ability(ghired, ApiType.CopyPermanent);
        ghiredCopy.setActivatingPlayer(p);
        System.out.printf("TRACE commander-pairs|ghired-next-turn|soldiers|%d|old-copy-target|%b|legionnaire-tapped|%b%n",
                tokens(p, "Soldier").size(), ghiredCopy.canTarget(soldier), legionnaire.isTapped());
    }

    private static List<Card> celebrantTokens(Player player) {
        return tokens(player, "Warrior").stream().filter(c -> c.getName().equals("Combat Celebrant")).toList();
    }

    private static void targetRionya(Game game, Card original) {
        SpellAbility trigger = game.getStack().peekAbility();
        if (trigger == null || !trigger.getHostCard().getName().equals("Rionya, Fire Dancer")) {
            throw new AssertionError("expected Rionya's beginning-of-combat trigger");
        }
        trigger.resetTargets();
        trigger.getTargets().add(original);
    }

    private void rionyaCelebrant() {
        Game game = fixture(false);
        Player p = game.getPlayers().getFirst(), q = game.getPlayers().getLast();
        addCard("Rionya, Fire Dancer", p);
        Card original = addCard("Combat Celebrant", p), land = addCard("Mountain", p);
        Card enemy = addCard("Grizzly Bears", q);
        original.setCounters(CounterEnumType.P1P1, 1);
        original.setTapped(true);
        land.setTapped(true);
        enemy.setTapped(true);
        addCards("Mountain", 4, p);
        addCards("Forest", 2, p);
        addCard("Forest", q);
        finish(game);
        play(p, addCardToZone("Dragon Fodder", p, ZoneType.Hand).getFirstSpellAbility(), null);
        resolve(game);
        play(p, addCardToZone("Grizzly Bears", p, ZoneType.Hand).getFirstSpellAbility(), null);
        resolve(game);

        advance(game, PhaseType.COMBAT_BEGIN);
        targetRionya(game, original);
        play(p, addCardToZone("Lightning Bolt", p, ZoneType.Hand).getFirstSpellAbility(), sa -> sa.getTargets().add(q));
        play(q, addCardToZone("Giant Growth", q, ZoneType.Hand).getFirstSpellAbility(), sa -> sa.getTargets().add(enemy));
        while (!game.getStack().isEmpty()) resolve(game);
        List<Card> copies = celebrantTokens(p);
        System.out.printf("TRACE commander-pairs|rionya-count|copies|%d|haste|%b|counters|%d%n",
                copies.size(), copies.stream().allMatch(c -> c.hasKeyword(Keyword.HASTE)),
                copies.stream().mapToInt(c -> c.getCounters(CounterEnumType.P1P1)).sum());

        Card attacker = copies.getFirst();
        var phase = game.getPhaseHandler();
        p.runWithController(() -> advance(game, PhaseType.COMBAT_DECLARE_ATTACKERS),
                new PlayerControllerAi(game, p, p.getLobbyPlayer()) {
                    @Override public void declareAttackers(Player who, Combat combat) {
                        combat.addAttacker(attacker, q);
                    }
                    @Override public List<Card> exertAttackers(List<Card> eligible) {
                        if (!eligible.contains(attacker)) throw new AssertionError("copy cannot exert");
                        return List.of(attacker);
                    }
                });
        if (attacker.getExertedThisTurn() != 1 || !original.isTapped()) throw new AssertionError("expected a paid exert");
        resolve(game);
        System.out.printf("TRACE commander-pairs|celebrant-extra|source-tapped|%b|other-tapped|%b|land-tapped|%b|enemy-tapped|%b|extra|%b%n",
                attacker.isTapped(), original.isTapped(), land.isTapped(), enemy.isTapped(),
                phase.hasExtraPhaseAfter(PhaseType.COMBAT_END, PhaseType.COMBAT_BEGIN));

        p.runWithController(() -> {
            if (!phase.devAdvanceToPhase(PhaseType.MAIN2, () -> {
                finish(game);
                if (!game.getStack().isEmpty()) {
                    targetRionya(game, original);
                    resolve(game);
                }
            })) throw new AssertionError("could not finish the extra combat");
        }, new PlayerControllerAi(game, p, p.getLobbyPlayer()) {
            @Override public void declareAttackers(Player who, Combat combat) { }
        });
        System.out.printf("TRACE commander-pairs|rionya-extra|copies|%d%n", celebrantTokens(p).size());
        advance(game, PhaseType.END_OF_TURN);
        while (!game.getStack().isEmpty()) resolve(game);
        System.out.printf("TRACE commander-pairs|rionya-end|tokens|%d|original|%b%n",
                celebrantTokens(p).size(), original.isInPlay());
    }

    private static long tappedLands(Player player) {
        return player.getCardsIn(ZoneType.Battlefield).stream().filter(c -> c.isLand() && c.isTapped()).count();
    }

    private static SpellAbility classLevel(Card host, int level) {
        return host.getSpellAbilities().stream().filter(sa -> sa.getApi() == ApiType.ClassLevelUp
                && sa.isClassLevelNAbility(level - 1)).findFirst().orElseThrow();
    }

    private static SpellAbility topFromLibrary(Game game, Player player) {
        return ComputerUtilAbility.getSpellAbilities(ComputerUtilAbility.getAvailableCards(game, player), player)
                .stream().filter(sa -> sa.isSpell() && sa.getHostCard().isInZone(ZoneType.Library)
                        && sa.getHostCard().getName().equals("Sensei's Divining Top")).findFirst().orElseThrow();
    }

    private void fortuneTeller() {
        Game game = fixture(false);
        Player p = game.getPlayers().getFirst();
        Card host = addCard("Fortune Teller's Talent", p);
        Card top = addCard("Sensei's Divining Top", p);
        addCards("Island", 7, p);
        Card island = addCardToZone("Island", p, ZoneType.Library);
        addCardToZone("Mountain", p, ZoneType.Library);
        addCardToZone("Forest", p, ZoneType.Library);
        Card seed = addCardToZone("Ornithopter", p, ZoneType.Hand);
        Card handTop = addCardToZone("Sensei's Divining Top", p, ZoneType.Hand);
        finish(game);
        play(p, classLevel(host, 2), null);
        if (host.getClassLevel() != 1) throw new AssertionError("Class levels only change on resolution");
        resolve(game);
        System.out.printf("TRACE commander-pairs|talent-two|level|%d|lands-tapped|%d|may-play|%b%n",
                host.getClassLevel(), tappedLands(p), p.canPlayLand(island, false, null));
        play(p, seed.getFirstSpellAbility(), null);
        resolve(game);
        if (!p.canPlayLand(island, false, null)) throw new AssertionError("Class did not let its caster play the top land");
        p.playLand(island, null);
        finish(game);
        System.out.printf("TRACE commander-pairs|talent-land|library|%d|lands-left|%d%n",
                p.getCardsIn(ZoneType.Library).size(), p.getMaxLandPlays() - p.getLandsPlayedThisTurn());

        play(p, ability(top, ApiType.Draw), null);
        resolve(game);
        play(p, topFromLibrary(game, p), null);
        resolve(game);
        if (tappedLands(p) != 5) throw new AssertionError("Level two did not charge mana for Top");
        play(p, classLevel(host, 3), null);
        resolve(game);
        addCard("Island", p);
        finish(game);
        long beforeHand = tappedLands(p);
        play(p, handTop.getFirstSpellAbility(), null);
        resolve(game);
        System.out.printf("TRACE commander-pairs|talent-three|level|%d|hand-mana|%d|lands-tapped|%d%n",
                host.getClassLevel(), tappedLands(p) - beforeHand, tappedLands(p));

        top = find(p, ZoneType.Battlefield, "Sensei's Divining Top");
        play(p, ability(top, ApiType.Draw), null);
        resolve(game);
        Card drawn = find(p, ZoneType.Hand, "Forest");
        play(p, topFromLibrary(game, p), null);
        resolve(game);
        System.out.printf("TRACE commander-pairs|talent-top|drawn|%s|lands-tapped|%d|library|%d%n",
                drawn.getName(), tappedLands(p), p.getCardsIn(ZoneType.Library).size());
    }

    private void greaterGood() {
        Game game = fixture(false);
        Player p = game.getPlayers().getFirst(), q = game.getPlayers().getLast();
        Card host = addCard("Greater Good", p);
        addCard("Cryptcaller Chariot", p);
        addCard("Cryptcaller Chariot", q);
        Card anthem = addCard("Glorious Anthem", p), bears = addCard("Grizzly Bears", p);
        bears.setCounters(CounterEnumType.P1P1, 2);
        addCardToZone("Forest", p, ZoneType.Hand);
        addCardToZone("Island", p, ZoneType.Hand);
        for (String name : List.of("Mountain", "Wastes", "Swamp", "Island", "Plains", "Mountain", "Forest")) {
            addCardToZone(name, p, ZoneType.Library);
        }
        finish(game);
        if (bears.getNetPower() != 5) throw new AssertionError("the sacrifice should have five power");
        int libraryBefore = p.getCardsIn(ZoneType.Library).size();
        play(p, ability(host, ApiType.Draw), null);
        boolean sacrificed = p.getCardsIn(ZoneType.Graveyard).stream().anyMatch(c -> c.getName().equals("Grizzly Bears"));
        System.out.printf("TRACE commander-pairs|greater-good-cost|sacrificed|%b|drawn|%d|stack|%d%n",
                sacrificed, libraryBefore - p.getCardsIn(ZoneType.Library).size(), game.getStack().size());

        destroy(game, anthem);
        int graveBefore = p.getCardsIn(ZoneType.Graveyard).size();
        p.runWithController(() -> resolve(game), new PlayerControllerAi(game, p, p.getLobbyPlayer()) {
            @Override
            public CardCollection chooseCardsToDiscardFrom(Player player, SpellAbility sa,
                    CardCollection valid, int min, int max, CardCollectionView visible) {
                if (sa.getHostCard() == host) {
                    if (valid.size() != 7 || min != 3 || max != 3) throw new AssertionError("wrong post-draw hand or discard count");
                    return new CardCollection(valid.stream().filter(c -> List.of("Forest", "Mountain", "Wastes").contains(c.getName())).toList());
                }
                return super.chooseCardsToDiscardFrom(player, sa, valid, min, max, visible);
            }
        });
        System.out.printf("TRACE commander-pairs|greater-good-discard|drawn|%d|discarded|%d|remaining|%d|triggers|%d%n",
                libraryBefore - p.getCardsIn(ZoneType.Library).size(), p.getCardsIn(ZoneType.Graveyard).size() - graveBefore,
                p.getCardsIn(ZoneType.Hand).size(), game.getStack().size());
        resolve(game);
        List<Card> zombies = tokens(p, "Zombie");
        System.out.printf("TRACE commander-pairs|chariot-zombies|count|%d|tapped|%d|opposing|%d%n",
                zombies.size(), zombies.stream().filter(Card::isTapped).count(), tokens(q, "Zombie").size());
    }

    private void chariotRandomDiscard() {
        Game game = fixture(false);
        Player p = game.getPlayers().getFirst(), q = game.getPlayers().getLast();
        addCard("Cryptcaller Chariot", p);
        addCard("Cryptcaller Chariot", q);
        addCards("Swamp", 2, p);
        for (String name : List.of("Forest", "Mountain", "Swamp")) addCardToZone(name, q, ZoneType.Hand);
        Card hymn = addCardToZone("Hymn to Tourach", p, ZoneType.Hand);
        finish(game);
        play(p, hymn.getFirstSpellAbility(), sa -> sa.getTargets().add(q));
        resolve(game);
        int triggers = game.getStack().size();
        resolve(game);
        System.out.printf("TRACE commander-pairs|chariot-random|hand|%d|triggers|%d|victim-tokens|%d|caster-tokens|%d%n",
                q.getCardsIn(ZoneType.Hand).size(), triggers, tokens(q, "Zombie").size(), tokens(p, "Zombie").size());
    }

    private void spawnsire() {
        Game game = fixture(true);
        Player p = game.getPlayers().getFirst(), q = game.getPlayers().getLast();
        Card host = addCard("Spawnsire of Ulamog", p);
        addCard("Training Grounds", p);
        addCards("Island", 2, p);
        Card targetOne = addCard("Forest", q), targetTwo = addCard("Forest", q);
        Card first = addCardToZone("Ulamog, the Ceaseless Hunger", p, ZoneType.Sideboard);
        Card second = addCardToZone("Eldrazi Devastator", p, ZoneType.Sideboard);
        addCardToZone("Plains", p, ZoneType.Sideboard);
        addCardToZone("Grizzly Bears", p, ZoneType.Sideboard);
        addCardToZone("Eldrazi Devastator", q, ZoneType.Sideboard);
        finish(game);
        play(p, ability(host, ApiType.Token), null);
        resolve(game);
        System.out.printf("TRACE commander-pairs|spawnsire-tokens|spawn|%d|lands-tapped|%d|source-tapped|%b%n",
                tokens(p, "Spawn").size(), tappedLands(p), host.isTapped());

        addCards("Island", 16, p);
        finish(game);
        play(p, ability(host, ApiType.Play), null);
        System.out.printf("TRACE commander-pairs|spawnsire-payment|spawn|%d|lands-tapped|%d|outside|%d%n",
                tokens(p, "Spawn").size(), tappedLands(p), p.getCardsIn(ZoneType.Sideboard).size());
        p.runWithController(() -> resolve(game), new PlayerControllerAi(game, p, p.getLobbyPlayer()) {
            private int picked;

            @Override
            public <T extends GameEntity> T chooseSingleEntityForEffect(FCollectionView<T> options,
                    DelayedReveal reveal, SpellAbility sa, String title, boolean optional,
                    Player targeted, Map<String, Object> params) {
                if (sa.getHostCard() == host && sa.getApi() == ApiType.Play) {
                    if (options.size() != 2 - picked) throw new AssertionError("unexpected outside-game candidates: " + options);
                    Card selected = picked++ == 0 ? first : second;
                    return options.stream().filter(card -> card == selected).findFirst().orElseThrow();
                }
                return super.chooseSingleEntityForEffect(options, reveal, sa, title, optional, targeted, params);
            }
        });
        SpellAbility exile = game.getStack().peekAbility();
        if (!(exile instanceof WrappedAbility) || !exile.getHostCard().getName().equals(first.getName())) {
            throw new AssertionError("Ulamog's cast trigger should be above both spells");
        }
        exile.resetTargets();
        exile.getTargets().add(targetOne);
        exile.getTargets().add(targetTwo);
        resolve(game);
        System.out.printf("TRACE commander-pairs|spawnsire-cast|spells|%d|outside|%d|foreign|%d|exiled|%d%n",
                game.getStack().size(), p.getCardsIn(ZoneType.Sideboard).size(),
                q.getCardsIn(ZoneType.Sideboard).size(), q.getCardsIn(ZoneType.Exile).size());
    }

    private void converge() {
        Game game = fixture(false);
        Player p = game.getPlayers().getFirst();
        Card horse = addCard("Workhorse", p);
        horse.setCounters(CounterEnumType.P1P1, 4);
        for (String land : new String[]{"Plains", "Island", "Plains", "Wastes"}) mana(addCard(land, p), null);
        play(p, addCardToZone("Crystalline Crawler", p, ZoneType.Hand).getFirstSpellAbility(), null);
        resolve(game);
        Card crawler = find(p, ZoneType.Battlefield, "Crystalline Crawler");
        System.out.printf("TRACE commander-pairs|converge|%d%n", crawler.getCounters(CounterEnumType.P1P1));
        mana(crawler, "G");
        for (int i = 0; i < 4; i++) mana(horse, null);
        System.out.printf("TRACE commander-pairs|counter-mana|crawler-counters|%d|horse-died|%b|mana|%d%n",
                crawler.getCounters(CounterEnumType.P1P1), horse.isInZone(ZoneType.Graveyard), p.getManaPool().totalMana());
    }

    private void counters() {
        Game game = fixture(false);
        Player p = game.getPlayers().getFirst(), q = game.getPlayers().getLast();
        Card bill = addCard("Bristly Bill, Spine Sower", p);
        bill.setCounters(CounterEnumType.P1P1, 1);
        Card horse = addCard("Workhorse", p), other = addCard("Workhorse", q);
        horse.setCounters(CounterEnumType.P1P1, 4);
        other.setCounters(CounterEnumType.P1P1, 4);
        Card scepter = addCard("Magistrate's Scepter", p);
        scepter.setCounters(CounterEnumType.CHARGE, 3);
        addCards("Forest", 2, p);
        addCards("Plains", 3, p);
        finish(game);
        play(p, ability(bill, ApiType.MultiplyCounter), null);
        resolve(game);
        System.out.printf("TRACE commander-pairs|double|%d|%d|%d%n", bill.getCounters(CounterEnumType.P1P1),
                horse.getCounters(CounterEnumType.P1P1), other.getCounters(CounterEnumType.P1P1));
        play(p, ability(scepter, ApiType.AddTurn), null);
        resolve(game);
        System.out.printf("TRACE commander-pairs|extra-turn|charge|%d|queued|%d%n", scepter.getCounters(CounterEnumType.CHARGE),
                game.getPhaseHandler().getExtraTurnForPlayer(p));
    }

    private void proliferate() {
        Game game = fixture(false);
        Player p = game.getPlayers().getFirst();
        Card scepter = addCard("Magistrate's Scepter", p);
        scepter.setCounters(CounterEnumType.CHARGE, 1);
        addCards("Forest", 3, p);
        addCards("Island", 3, p);
        addCard("Plains", p);
        play(p, addCardToZone("Merfolk Skydiver", p, ZoneType.Hand).getFirstSpellAbility(), null);
        resolve(game);
        resolve(game);
        Card merfolk = find(p, ZoneType.Battlefield, "Merfolk Skydiver");
        play(p, ability(merfolk, ApiType.Proliferate), null);
        resolve(game);
        System.out.printf("TRACE commander-pairs|proliferate|merfolk|%d|charge|%d|tapped|%b%n",
                merfolk.getCounters(CounterEnumType.P1P1), scepter.getCounters(CounterEnumType.CHARGE), merfolk.isTapped());
    }

    private void blink() {
        Game game = fixture(false);
        Player p = game.getPlayers().getFirst();
        Card emiel = addCard("Emiel the Blessed", p);
        Card horse = addCard("Workhorse", p);
        horse.setCounters(CounterEnumType.P1P1, 3);
        addCards("Wastes", 3, p);
        addCards("Plains", 3, p);
        finish(game);
        play(p, ability(emiel, ApiType.ChangeZone), sa -> sa.getTargets().add(horse));
        resolve(game);
        Card returned = find(p, ZoneType.Battlefield, "Workhorse");
        int counters = returned.getCounters(CounterEnumType.P1P1);
        resolve(game);
        addCard("Plains", p);
        addCard("Plains", p);
        addCard("Plains", p);
        play(p, addCardToZone("Pearled Unicorn", p, ZoneType.Hand).getFirstSpellAbility(), null);
        resolve(game);
        resolve(game);
        System.out.printf("TRACE commander-pairs|blink|horse|%d|unicorn|%d%n", counters,
                find(p, ZoneType.Battlefield, "Pearled Unicorn").getCounters(CounterEnumType.P1P1));
    }

    private void storm(boolean blocked) {
        Game game = fixture(true);
        Player host = game.getPlayers().getFirst(), actor = game.getPlayers().getLast();
        addCard("Possibility Storm", host);
        if (blocked) addCard("Drannith Magistrate", host);
        for (String name : new String[]{"Shock", "Sol Ring", "Forest"}) addCardToZone(name, actor, ZoneType.Library);
        finish(game);
        play(actor, addCardToZone("Ornithopter", actor, ZoneType.Hand).getFirstSpellAbility(), null);
        resolve(game);
        String spell = game.getStack().isEmpty() ? "-" : game.getStack().peekAbility().getHostCard().getName();
        System.out.printf("TRACE commander-pairs|storm|blocked|%b|spell|%s|library|%d%n", blocked, spell,
                actor.getCardsIn(ZoneType.Library).size());
    }

    private static final class ComboAssemblyFixture extends forge.ai.AITest {
        Game create() { return initAndCreateGame(); }
    }

    private void spellLimitAssembly() {
        for (String limiter : List.of("Rule of Law", "Eidolon of Rhetoric", "Arcane Laboratory", "Deafening Silence")) {
            for (String engine : List.of("Knowledge Pool", "Possibility Storm")) {
                Game game = new ComboAssemblyFixture().create();
                Player actor = game.getPlayers().getLast();
                for (String land : List.of("Plains", "Island", "Swamp", "Mountain", "Forest")) {
                    addCards(land, 5, actor);
                }
                for (int i = 0; i < 20; i++) addCardToZone("Plains", actor, ZoneType.Library);
                Card payoff = addCardToZone(engine, actor, ZoneType.Hand);
                addCardToZone(limiter, actor, ZoneType.Hand);
                game.AI_FLAT_MONTE_CARLO = true;
                game.AI_TIMEOUT = 10;
                var controller = (PlayerControllerAi) actor.getController();
                var first = controller.chooseSpellAbilityToPlay().getFirst();
                if (!first.getHostCard().getName().equals(limiter)) throw new AssertionError(first);
                play(actor, first, null);
                resolve(game);

                var normal = (forge.game.spellability.Spell) payoff.getFirstSpellAbility();
                normal.setActivatingPlayer(actor);
                Card proposed = normal.canPlayFromHost();
                boolean ordinary = proposed != null && normal.checkRestrictions(proposed, actor);
                var second = controller.chooseSpellAbilityToPlay().getFirst();
                if (ordinary || !second.getHostCard().getName().equals(engine)) throw new AssertionError(second);
                play(actor, second, null);
                while (!game.getStack().isEmpty()) resolve(game);
                boolean assembled = actor.getCardsIn(ZoneType.Battlefield).stream().anyMatch(card -> card.getName().equals(engine));
                if (!assembled || !actor.getCardsIn(ZoneType.Hand).isEmpty()) throw new AssertionError(engine);
                System.out.printf("TRACE commander-pairs|spell-limit-assembly|%s|%s|ordinary|%b|assembled|%b%n",
                        limiter, engine, ordinary, assembled);
            }
        }
    }

    public static void main(String[] args) {
        var trace = new CommanderPairCardsTrace();
        trace.initializeModel();
        trace.converge();
        trace.counters();
        trace.proliferate();
        trace.blink();
        trace.storm(false);
        trace.storm(true);
        trace.spellLimitAssembly();
        trace.tradewind();
        trace.hazel();
        var win = trace.revel(false);
        var interrupted = trace.revel(true);
        System.out.printf("TRACE commander-pairs|revel|own-death|%d|opposing-deaths|%d|nine-trigger|%b|interrupted-win|%b|win|%b%n",
                win.ownDeaths(), win.opposingDeaths(), win.nineTrigger(), interrupted.win(), win.win());
        trace.revelSweep();
        trace.scalelord();
        trace.scalelordBatch();
        trace.caseyTerror(false);
        trace.caseyTerror(true);
        trace.terrorSweep();
        trace.caseyOpposingCounter();
        int set = trace.torgaarLife(false);
        int declined = trace.torgaarLife(true);
        System.out.printf("TRACE commander-pairs|torgaar-life|starting|41|before|33|after|%d|declined|%d%n", set, declined);
        trace.torgaarBloodletter();
        trace.ghiredLegionnaire();
        trace.rionyaCelebrant();
        trace.spawnsire();
        trace.fortuneTeller();
        trace.greaterGood();
        trace.chariotRandomDiscard();
        trace.howlsquadMantle();
        trace.counterSpeed();
        trace.fixedSpeedMana();
        trace.sandsTogglesTaps();
        trace.tawnosCopiesSands();
        trace.tawnosRetargetsBallista();
        trace.jonDonation(true);
        trace.jonDonation(false);
        trace.jonSacrificeLayer();
        trace.jonStateLoop();
        trace.marjhanState();
        trace.marjhanFetchedIsland();
        trace.stateSacrificePresence("Covetous Dragon", "Sol Ring");
        trace.stateSacrificePresence("Emperor Crocodile", "Grizzly Bears");
        trace.marjhanUntapAndAttack();
        var serpent = trace.marjhanDamage(false);
        System.out.printf("TRACE commander-pairs|marjhan-damage|damage|%d|power|%d|lost-target-power|%d%n",
                serpent.damage(), serpent.power(), trace.marjhanDamage(true).power());
    }
}
