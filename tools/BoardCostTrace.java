package forge.ai.simulation;

import forge.ai.AiPlayDecision;
import forge.ai.ComputerUtil;
import forge.ai.ComputerUtilCost;
import forge.ai.FlatMonteCarloComboAssemblyTest;
import forge.ai.PlayerControllerAi;
import forge.card.CardStateName;
import forge.game.Game;
import forge.game.GameActionUtil;
import forge.game.GameEntity;
import forge.game.GameStage;
import forge.game.ability.AbilityKey;
import forge.game.ability.ApiType;
import forge.game.ability.effects.CharmEffect;
import forge.game.card.Card;
import forge.game.card.CardCollection;
import forge.game.card.CardCollectionView;
import forge.game.card.CardZoneTable;
import forge.game.card.CounterEnumType;
import forge.game.combat.Combat;
import forge.game.combat.CombatUtil;
import forge.game.cost.Cost;
import forge.game.cost.CostPayment;
import forge.game.phase.PhaseType;
import forge.game.player.Player;
import forge.game.player.PlayerActionConfirmMode;
import forge.game.spellability.OptionalCost;
import forge.game.spellability.SpellAbility;
import forge.game.trigger.WrappedAbility;
import forge.game.zone.ZoneType;
import forge.util.collect.FCollectionView;
import java.util.ArrayList;
import java.util.List;
import java.util.Map;
import java.util.stream.StreamSupport;

public final class BoardCostTrace extends SimulationTest {
    private record Board(Game game, Player actor, Player other) {}

    private Board fixture() {
        Game game = initAndCreateGame();
        Player actor = game.getPlayers().get(0);
        Player other = game.getPlayers().get(1);
        for (Player player : List.of(actor, other)) {
            player.setTeam(player == actor ? 0 : 1);
            player.setLife(20, null);
            addCardToZone("Island", player, ZoneType.Library);
        }
        game.getPhaseHandler().devModeSet(PhaseType.MAIN1, actor);
        return new Board(game, actor, other);
    }

    private static void finish(Game game) {
        game.getAction().checkStateEffects(true);
        while (game.getStack().addAllTriggeredAbilitiesToStack()) {
            // Announcement can add more triggered abilities.
        }
    }

    private static SpellAbility ability(Card host, ApiType api) {
        return host.getSpellAbilities().stream().filter(a -> a.getApi() == api)
                .findFirst().orElseThrow();
    }

    private static void announce(Board board, SpellAbility ability, GameEntity target) {
        if (!tryAnnounce(board, ability, target)) {
            throw new AssertionError("Could not pay " + ability);
        }
    }

    private static boolean tryAnnounce(Board board, SpellAbility ability, GameEntity target) {
        ability.setActivatingPlayer(board.actor());
        ability.resetTargets();
        boolean paid = ((PlayerControllerAi) board.actor().getController()).playWithRollback(
                ability, a -> {
                    if (target != null) a.getTargets().add(target);
                });
        if (paid) {
            finish(board.game());
        }
        return paid;
    }

    private static void resolve(Board board) {
        board.game().getStack().resolveStack();
        finish(board.game());
    }

    private static int graveyard(Player who) {
        return who.getCardsIn(ZoneType.Graveyard).size();
    }

    private static long tappedLands(Player who) {
        return who.getCardsIn(ZoneType.Battlefield).stream()
                .filter(c -> c.isLand() && c.isTapped()).count();
    }

    private static void stats(Board board, Card target, String phase) {
        boolean present = board.game().getCardsIn(ZoneType.Battlefield).contains(target);
        System.out.printf("TRACE board-cost|%s|%d|%d|%d%n", phase,
                present ? target.getNetPower() : 0, present ? target.getNetToughness() : 0,
                board.game().getStack().size());
    }

    private static void dreadwing(Board board, Card host, String stage) {
        System.out.printf("TRACE board-cost|dreadwing-%s|%d|%d|%b|%d%n",
                stage, host.getNetPower(), host.getNetToughness(), host.hasKeyword("Flying"),
                board.game().getStack().size());
    }

    private static void vanguard(Board board, Card host, String stage) {
        System.out.printf("TRACE board-cost|vanguard-%s|%d|%b|%d%n",
                stage, board.actor().getLife(), host.isInPlay() && host.hasKeyword("Indestructible"),
                board.game().getStack().size());
    }

    private void runDevotedDruid() {
        for (String label : List.of("plain", "vizier", "opponent", "solemnity", "melira")) {
            Board board = fixture();
            Player actor = board.actor();
            Card druid = addCard("Devoted Druid", actor);
            druid.setSickness(false);
            if (label.equals("vizier") || label.equals("solemnity")) addCard("Vizier of Remedies", actor);
            if (label.equals("opponent")) addCard("Vizier of Remedies", board.other());
            if (label.equals("solemnity")) addCard("Solemnity", board.other());
            if (label.equals("melira")) addCard("Melira, Sylvok Outcast", actor);
            finish(board.game());
            SpellAbility mana = druid.getSpellAbilities().stream().filter(SpellAbility::isManaAbility).findFirst().orElseThrow();
            SpellAbility untap = ability(druid, ApiType.Untap);
            for (int i = 1; i <= (label.equals("vizier") ? 3 : 1); i++) {
                mana.setActivatingPlayer(actor);
                untap.setActivatingPlayer(actor);
                if (!ComputerUtil.playNoStack(actor, mana, board.game(), false)) throw new AssertionError("Expected mana");
                boolean activated = ComputerUtil.playStack(untap, actor, board.game());
                if (activated != (!label.equals("solemnity") && !label.equals("melira"))) {
                    throw new AssertionError("Unexpected counter cost legality for " + label);
                }
                finish(board.game());
                devoted(board, druid, label, i, "paid", activated);
                if (activated) {
                    resolve(board);
                    devoted(board, druid, label, i, "resolved", true);
                }
            }
        }
        new FlatMonteCarloComboAssemblyTest().theComboIsPutTogetherWhenAllItsCardsAreInHand("Devoted Druid + Vizier of Remedies");
        System.out.println("Java passed the original Devoted Druid + Vizier of Remedies combo assembly scenario.");
    }

    private static void devoted(Board board, Card druid, String label, int iteration, String stage, boolean activated) {
        System.out.printf("TRACE board-cost|druid-%s-%d-%s|%b|%b|%d|%d%n", label, iteration, stage, activated,
                druid.isTapped(), druid.getCounters(CounterEnumType.M1M1), board.actor().getManaPool().totalMana());
    }

    private static void nextTurn(Board board) {
        var phases = board.game().getPhaseHandler();
        phases.devModeSet(PhaseType.END_OF_TURN, phases.getPlayerTurn(), phases.getTurn());
        if (!phases.devAdvanceThroughTurnEnd(PhaseType.MAIN1, () -> {
            if (!board.game().getStack().isEmpty()) resolve(board);
        })) {
            throw new AssertionError("Could not begin the next turn");
        }
        finish(board.game());
    }

    private static boolean canActivate(Board board, SpellAbility ability, Card target) {
        ability.setActivatingPlayer(board.actor());
        ability.resetTargets();
        if (target != null) ability.getTargets().add(target);
        boolean available = ability.canPlay() && ability.getPayCosts().canPay(ability, board.actor(), false);
        ability.resetTargets();
        return available;
    }

    private static boolean canActivate(Board board, Card source, ApiType api) {
        return canActivate(board, ability(source, api), null);
    }

    private void runActivationLimits() {
        Board mage = fixture();
        Card host = addCard("Beetleform Mage", mage.actor());
        for (String land : List.of("Island", "Forest", "Island", "Forest")) addCard(land, mage.actor());
        addCard("Island", mage.other());
        announce(mage, ability(host, ApiType.Pump), null);
        if (canActivate(mage, host, ApiType.Pump)) throw new AssertionError("Mage can activate again on the stack");
        var pending = mage.game().getStack().iterator().next().getSpellAbility();
        var stifle = ability(addCardToZone("Stifle", mage.other(), ZoneType.Hand), ApiType.Counter);
        stifle.setActivatingPlayer(mage.other());
        if (!((PlayerControllerAi) mage.other().getController()).playWithRollback(
                stifle, a -> a.getTargets().add(pending))) throw new AssertionError("Could not cast Stifle");
        resolve(mage);
        System.out.printf("TRACE board-cost|beetleform-countered|%d|%b|%d%n",
                host.getNetPower(), canActivate(mage, host, ApiType.Pump), mage.game().getStack().size());
        nextTurn(mage);
        boolean available = canActivate(mage, host, ApiType.Pump);
        announce(mage, ability(host, ApiType.Pump), null);
        resolve(mage);
        System.out.printf("TRACE board-cost|beetleform-next-turn|%d|%b|%d%n",
                host.getNetPower(), available, mage.game().getStack().size());

        Board control = fixture();
        Card stolen = addCard("Beetleform Mage", control.actor());
        addCard("Island", control.actor());
        addCard("Forest", control.actor());
        for (String land : List.of("Island", "Island", "Island", "Island", "Island", "Forest")) {
            addCard(land, control.other());
        }
        addCard("Vedalken Orrery", control.other());
        announce(control, ability(stolen, ApiType.Pump), null);
        Card aura = addCardToZone("Control Magic", control.other(), ZoneType.Hand);
        Board opponent = new Board(control.game(), control.other(), control.actor());
        announce(opponent, ability(aura, ApiType.Attach), stolen);
        resolve(control);
        if (stolen.getController() != opponent.actor()) throw new AssertionError("Control Magic failed");
        boolean couldReuse = canActivate(opponent, stolen, ApiType.Pump);
        resolve(control);
        System.out.printf("TRACE board-cost|beetleform-transferred|%d|%b|%d%n",
                stolen.getNetPower(), couldReuse, control.game().getStack().size());

        Board pig = fixture();
        Card original = addCard("First Little Pig", pig.actor());
        for (int i = 0; i < 4; i++) addCard("Plains", pig.actor());
        Card ring = addCard("Sol Ring", pig.other());
        Card anthem = addCard("Glorious Anthem", pig.other());
        announce(pig, ability(original, ApiType.ChangeZone), ring);
        resolve(pig);
        nextTurn(pig);
        System.out.printf("TRACE board-cost|pig-spent|%d|%b|%d%n",
                pig.other().getCardsIn(ZoneType.Exile).size(),
                canActivate(pig, ability(original, ApiType.ChangeZone), anthem), pig.game().getStack().size());
        Card inHand = pig.game().getAction().moveToHand(original, null);
        Card restored = pig.game().getAction().moveToPlay(inHand, pig.actor(), null, AbilityKey.newMap());
        finish(pig.game());
        boolean newUse = canActivate(pig, ability(restored, ApiType.ChangeZone), anthem);
        announce(pig, ability(restored, ApiType.ChangeZone), anthem);
        resolve(pig);
        System.out.printf("TRACE board-cost|pig-returned|%d|%b|%d%n",
                pig.other().getCardsIn(ZoneType.Exile).size(), newUse, pig.game().getStack().size());

        Board exhaust = fixture();
        Card refueler = addCard("Elvish Refueler", exhaust.actor());
        Card guardian = addCard("Greenbelt Guardian", exhaust.actor());
        for (int i = 0; i < 10; i++) addCard("Forest", exhaust.actor());
        for (Card card : List.of(refueler, guardian)) {
            announce(exhaust, ability(card, ApiType.PutCounter), null);
            resolve(exhaust);
        }
        exhaustState(exhaust, refueler, guardian, "spent");
        nextTurn(exhaust);
        exhaustState(exhaust, refueler, guardian, "opponent-turn");
        nextTurn(exhaust);
        announce(exhaust, ability(guardian, ApiType.PutCounter), null);
        resolve(exhaust);
        exhaustState(exhaust, refueler, guardian, "refueled");
    }

    private static void exhaustState(Board board, Card refueler, Card guardian, String stage) {
        System.out.printf("TRACE board-cost|exhaust-%s|%d|%d|%b|%d%n", stage,
                refueler.getCounters(CounterEnumType.P1P1), guardian.getCounters(CounterEnumType.P1P1),
                canActivate(board, refueler, ApiType.PutCounter), board.game().getStack().size());
    }

    private static void attack(Board board, Card attacker) {
        attacker.setSickness(false);
        board.actor().runWithController(() -> {
            if (!board.game().getPhaseHandler().devAdvanceToPhase(
                    PhaseType.COMBAT_DECLARE_ATTACKERS, () -> finish(board.game()))) {
                throw new AssertionError("Could not declare attackers");
            }
        }, new PlayerControllerAi(board.game(), board.actor(), board.actor().getLobbyPlayer()) {
            @Override
            public void declareAttackers(Player who, Combat combat) {
                combat.addAttacker(attacker, board.other());
            }
        });
        finish(board.game());
        if (attacker.getDamageHistory().getCreatureAttacksThisTurn() == 0) {
            throw new AssertionError("Expected " + attacker + " to have attacked");
        }
    }

    private static long tokens(Player actor, String type) {
        return actor.getCardsIn(ZoneType.Battlefield).stream()
                .filter(c -> c.isToken() && c.getType().hasSubtype(type)).count();
    }

    private void runBoast() {
        for (String mode : List.of("default", "birgi")) {
            Board board = fixture();
            Card usher = addCard("Usher of the Fallen", board.actor());
            for (int i = 0; i < 6; i++) addCard("Plains", board.actor());
            if (mode.equals("birgi")) addCard("Birgi, God of Storytelling", board.actor());
            boolean beforeAttack = canActivate(board, usher, ApiType.Token);
            attack(board, usher);
            if (!canActivate(board, usher, ApiType.Token)) throw new AssertionError("Could not boast after attacking");
            announce(board, ability(usher, ApiType.Token), null);
            resolve(board);
            if (canActivate(board, usher, ApiType.Token)) {
                announce(board, ability(usher, ApiType.Token), null);
                resolve(board);
            }
            System.out.printf("TRACE board-cost|boast-%s|%b|%d|%b|%d%n", mode,
                    beforeAttack, tokens(board.actor(), "Warrior"),
                    canActivate(board, usher, ApiType.Token), board.game().getStack().size());
        }

        for (int count : List.of(3, 4)) {
            Board board = fixture();
            Card dragonkin = addCard("Dragonkin Berserker", board.actor());
            addCard("Mountain", board.actor());
            for (int i = 0; i < count; i++) addCard("Shivan Dragon", board.actor());
            addCard("Shivan Dragon", board.other());
            attack(board, dragonkin);
            SpellAbility action = ability(dragonkin, ApiType.Token);
            action.setActivatingPlayer(board.actor());
            boolean paid = action.canPlay() && ComputerUtilCost.canPayCost(action, board.actor(), false);
            if (paid) {
                announce(board, action, null);
                resolve(board);
            }
            System.out.printf("TRACE board-cost|boast-dragon-%s|%b|%d|%d%n",
                    count == 4 ? "four-dragons" : "one-short", paid, tokens(board.actor(), "Dragon"),
                    board.game().getStack().size());
        }

        Board mana = fixture();
        addCard("Birgi, God of Storytelling", mana.actor());
        addCard("Mountain", mana.actor());
        var shock = addCardToZone("Shock", mana.actor(), ZoneType.Hand);
        announce(mana, ability(shock, ApiType.DealDamage), mana.other());
        resolve(mana);
        resolve(mana);
        persistentMana(mana, "main");
        if (!mana.game().getPhaseHandler().devAdvanceToPhase(PhaseType.COMBAT_BEGIN, () -> finish(mana.game()))) {
            throw new AssertionError("Could not enter combat");
        }
        persistentMana(mana, "combat");
        nextTurn(mana);
        persistentMana(mana, "next-turn");

        Board exile = fixture();
        Card host = addCard("Birgi, God of Storytelling", exile.actor());
        if (!host.setState(CardStateName.Backside, true)) throw new AssertionError("Could not select Harnfel");
        finish(exile.game());
        addCardToZone("Forest", exile.actor(), ZoneType.Hand);
        addCardToZone("Shock", exile.actor(), ZoneType.Library);
        announce(exile, ability(host, ApiType.Dig), null);
        exile.game().getAction().moveToHand(host, null);
        finish(exile.game());
        resolve(exile);
        harnfelPermissions(exile, "exiles");
        nextTurn(exile);
        harnfelPermissions(exile, "expires");
    }

    private static void persistentMana(Board board, String stage) {
        System.out.printf("TRACE board-cost|birgi-mana-%s|%d|%d|%d%n", stage,
                board.actor().getManaPool().totalMana(), board.other().getLife(), board.game().getStack().size());
    }

    private static void harnfelPermissions(Board board, String stage) {
        var exiled = board.actor().getCardsIn(ZoneType.Exile);
        long land = exiled.stream().filter(card -> card.isLand() && !card.mayPlay(board.actor()).isEmpty()).count();
        long spell = exiled.stream().filter(card -> !card.isLand() && !card.mayPlay(board.actor()).isEmpty()).count();
        System.out.printf("TRACE board-cost|harnfel-%s|%d|%d|%d|%d%n",
                stage, exiled.size(), land, spell, board.game().getStack().size());
    }

    private void runKeywordPumps() {
        Board wing = fixture();
        Card dreadwing = addCard("Dreadwing", wing.actor());
        for (String land : List.of("Island", "Mountain", "Plains")) addCard(land, wing.actor());
        announce(wing, ability(dreadwing, ApiType.Pump), null);
        dreadwing(wing, dreadwing, "paid");
        resolve(wing);
        dreadwing(wing, dreadwing, "resolved");

        Board life = fixture();
        Card vanguard = addCard("Adanto Vanguard", life.actor());
        addCard("Swamp", life.other());
        addCard("Swamp", life.other());
        Card terror = addCardToZone("Terror", life.other(), ZoneType.Hand);
        announce(new Board(life.game(), life.other(), life.actor()), ability(terror, ApiType.Destroy), vanguard);
        announce(life, ability(vanguard, ApiType.Pump), null);
        vanguard(life, vanguard, "paid");
        resolve(life);
        vanguard(life, vanguard, "resolved");
        resolve(life);
        vanguard(life, vanguard, "terror");

        Board group = fixture();
        Card hajar = addCard("Hajar, Loyal Bodyguard", group.actor());
        Card dog = addCard("Isamaru, Hound of Konda", group.actor());
        Card bear = addCard("Grizzly Bears", group.actor());
        Card foe = addCard("Yargle, Glutton of Urborg", group.other());
        announce(group, ability(hajar, ApiType.PumpAll), null);
        System.out.printf("TRACE board-cost|hajar-paid|%d|%b|%d%n",
                graveyard(group.actor()), dog.hasKeyword("Indestructible"), group.game().getStack().size());
        Card jasmine = addCard("Jasmine Boreal", group.actor());
        finish(group.game());
        resolve(group);
        System.out.printf("TRACE board-cost|hajar-resolved|%d|%d|%b|%b|%b|%b|%d%n",
                dog.getNetPower(), dog.getNetToughness(), dog.hasKeyword("Indestructible"),
                jasmine.hasKeyword("Indestructible"), bear.hasKeyword("Indestructible"),
                foe.hasKeyword("Indestructible"), group.game().getStack().size());

        for (String mode : List.of("retained", "cleared")) {
            Board board = fixture();
            Card glider = addCard("Steppe Glider", board.actor());
            addCard("Plains", board.actor());
            addCard("Plains", board.actor());
            Card target = addCard("Grizzly Bears", board.other());
            target.setCounters(CounterEnumType.P1P1, 1);
            finish(board.game());
            announce(board, ability(glider, ApiType.Pump), target);
            if (mode.equals("cleared")) {
                Card spitter = addCard("Fume Spitter", board.actor());
                announce(board, ability(spitter, ApiType.PutCounter), target);
                resolve(board);
            }
            resolve(board);
            System.out.printf("TRACE board-cost|glider-%s|%d|%b|%b|%d%n",
                    mode, target.getCounters(CounterEnumType.P1P1),
                    target.hasKeyword("Flying"), target.hasKeyword("Vigilance"), board.game().getStack().size());
        }

        Board evasion = fixture();
        Card attacker = addCard("Grizzly Bears", evasion.actor());
        Card enchantment = addCard("Dauthi Embrace", evasion.actor());
        addCard("Swamp", evasion.actor());
        addCard("Swamp", evasion.actor());
        Card normal = addCard("Hill Giant", evasion.other());
        Card shadow = addCard("Dauthi Slayer", evasion.other());
        announce(evasion, ability(enchantment, ApiType.Pump), attacker);
        resolve(evasion);
        System.out.printf("TRACE board-cost|shadow-blockers|%b|%b|%d%n",
                CombatUtil.canBlock(attacker, normal), CombatUtil.canBlock(attacker, shadow),
                evasion.game().getStack().size());
    }

    private void run() {
        for (String mode : List.of("stacked", "departed")) {
            Board board = fixture();
            Card host = addCard("Captive Flame", board.actor());
            addCard("Mountain", board.actor());
            addCard("Mountain", board.actor());
            Card bear = addCard("Grizzly Bears", board.actor());
            announce(board, ability(host, ApiType.Pump), bear);
            announce(board, ability(host, ApiType.Pump), bear);
            stats(board, bear, mode + "-paid");
            if (mode.equals("departed")) {
                board.game().getAction().moveToHand(bear, null);
                finish(board.game());
            }
            resolve(board);
            stats(board, bear, mode + "-first");
            resolve(board);
            stats(board, bear, mode + "-resolved");
        }

        Board sacrifice = fixture();
        Card agent = addCard("Agent of Shauku", sacrifice.actor());
        for (int i = 0; i < 2; i++) addCard("Swamp", sacrifice.actor());
        Card bear = addCard("Grizzly Bears", sacrifice.actor());
        announce(sacrifice, ability(agent, ApiType.Pump), bear);
        System.out.printf("TRACE board-cost|sacrifice-land-paid|%d|%d|%d%n",
                tappedLands(sacrifice.actor()), graveyard(sacrifice.actor()), sacrifice.game().getStack().size());
        resolve(sacrifice);
        stats(sacrifice, bear, "sacrifice-land-resolved");

        Board shrink = fixture();
        Card candle = addCard("Bloodtallow Candle", shrink.actor());
        for (int i = 0; i < 6; i++) addCard("Island", shrink.actor());
        Card myr = addCard("Darksteel Myr", shrink.other());
        announce(shrink, ability(candle, ApiType.Pump), myr);
        resolve(shrink);
        System.out.printf("TRACE board-cost|shrink-indestructible|%d|%d|%d%n",
                graveyard(shrink.actor()), graveyard(shrink.other()), shrink.game().getStack().size());

        for (String mode : List.of("untapped", "sick", "ready", "stunned")) {
            Board board = fixture();
            Card faerie = addCard("Silkbind Faerie", board.actor());
            addCard("Plains", board.actor());
            addCard("Island", board.actor());
            Card target = addCard("Grizzly Bears", board.other());
            faerie.setTapped(!mode.equals("untapped"));
            faerie.setSickness(mode.equals("sick"));
            if (mode.equals("stunned")) faerie.setCounters(CounterEnumType.STUN, 1);
            finish(board.game());
            SpellAbility action = ability(faerie, ApiType.Tap);
            action.setActivatingPlayer(board.actor());
            boolean allowed = action.getPayCosts().canPay(action, board.actor(), false);
            if (allowed) announce(board, action, target);
            System.out.printf("TRACE board-cost|%s-q-paid|%b|%b|%d|%d|%d%n",
                    mode, allowed, faerie.isTapped(), faerie.getCounters(CounterEnumType.STUN),
                    tappedLands(board.actor()), board.game().getStack().size());
            if (allowed) {
                resolve(board);
                System.out.printf("TRACE board-cost|%s-q-resolved|%b|%d%n",
                        mode, target.isTapped(), board.game().getStack().size());
            }
        }

        Board gleaner = fixture();
        Card host = addCard("Farmstead Gleaner", gleaner.actor());
        addCard("Plains", gleaner.actor());
        addCard("Island", gleaner.actor());
        host.setTapped(true);
        host.setSickness(false);
        announce(gleaner, ability(host, ApiType.PutCounter), null);
        System.out.printf("TRACE board-cost|gleaner-q-paid|%b|%d|%d%n",
                host.isTapped(), host.getCounters(CounterEnumType.P1P1), gleaner.game().getStack().size());
        resolve(gleaner);
        System.out.printf("TRACE board-cost|gleaner-q-resolved|%b|%d|%d%n",
                host.isTapped(), host.getCounters(CounterEnumType.P1P1), gleaner.game().getStack().size());
    }

    private void runCounterTransfer() {
        Board board = fixture();
        Card spike = addCard("Spike Feeder", board.actor());
        spike.setCounters(CounterEnumType.P1P1, 2);
        Card bear = addCard("Grizzly Bears", board.actor());
        addCards("Forest", 2, board.actor());
        addCard("Mountain", board.other());
        finish(board.game());
        SpellAbility transfer = ability(spike, ApiType.PutCounter);
        transfer.setActivatingPlayer(board.actor());
        var ai = ((PlayerControllerAi) board.actor().getController()).getAi();
        boolean before = ai.canPlaySa(transfer) == AiPlayDecision.WillPlay;
        Board opposing = new Board(board.game(), board.other(), board.actor());
        announce(opposing, addCardToZone("Shock", board.other(), ZoneType.Hand).getFirstSpellAbility(), spike);
        boolean responding = ai.canPlaySa(transfer) == AiPlayDecision.WillPlay;
        boolean choosesBear = transfer.getTargets().getFirstTargetedCard() == bear;
        if (responding) {
            announce(board, transfer, bear);
            resolve(board);
        }
        resolve(board);
        System.out.printf("TRACE board-cost|counter-transfer|%b|%b|%b|%b|%d%n", before, responding,
                choosesBear, spike.isInPlay(), bear.getCounters(CounterEnumType.P1P1));
    }

    private static void groupDraw(String label, Board board) {
        Player actor = board.actor(), other = board.other();
        System.out.printf("TRACE board-cost|group-loot-%s|%d/%d/%d/%d|%d/%d/%d/%d%n", label,
                actor.getLife(), actor.getCardsIn(ZoneType.Hand).size(), actor.getCardsIn(ZoneType.Library).size(), graveyard(actor),
                other.getLife(), other.getCardsIn(ZoneType.Hand).size(), other.getCardsIn(ZoneType.Library).size(), graveyard(other));
    }

    private void runGroupDrawDiscard() {
        Board narset = fixture();
        Card walker = addCard("Narset, Parter of Veils", narset.actor());
        walker.setCounters(CounterEnumType.LOYALTY, 5);
        Card land = addCard("Geier Reach Sanitarium", narset.actor());
        addCards("Island", 2, narset.actor());
        addCardToZone("Forest", narset.actor(), ZoneType.Hand);
        for (Player player : List.of(narset.actor(), narset.other())) {
            for (int i = 0; i < 11; i++) addCardToZone("Island", player, ZoneType.Library);
        }
        narset.game().getPhaseHandler().devModeSet(PhaseType.MAIN1, narset.other());
        finish(narset.game());
        narset.other().drawCards(1);
        SpellAbility activate = ability(land, ApiType.Draw);
        activate.setActivatingPlayer(narset.actor());
        boolean early = ((PlayerControllerAi) narset.actor().getController()).getAi().canPlaySa(activate) == AiPlayDecision.WillPlay;
        System.out.printf("TRACE board-cost|group-loot-geier-early|%b%n", early);
        announce(narset, activate, null);
        narset.game().getAction().moveToHand(land, null);
        finish(narset.game());
        resolve(narset);
        groupDraw("geier", narset);

        String[] names = {"Burning Inquiry", "Noggle Ransacker", "Urza's Guilt"};
        String[] labels = {"inquiry", "ransacker", "guilt"};
        for (int i = 0; i < names.length; i++) {
            Board board = fixture();
            for (Player player : List.of(board.actor(), board.other())) {
                for (int j = 0; j < 11; j++) addCardToZone("Island", player, ZoneType.Library);
                addCardToZone("Forest", player, ZoneType.Hand);
                addCardToZone("Grizzly Bears", player, ZoneType.Hand);
            }
            addCards("Island", 3, board.actor());
            addCard("Mountain", board.actor());
            addCard("Swamp", board.actor());
            announce(board, addCardToZone(names[i], board.actor(), ZoneType.Hand).getFirstSpellAbility(), null);
            while (!board.game().getStack().isEmpty()) resolve(board);
            groupDraw(labels[i], board);
        }
    }

    private void runCastCounters() {
        for (boolean solemnity : List.of(false, true)) {
            Board board = fixture();
            Card decree = addCard("Decree of Silence", board.actor());
            if (solemnity) addCard("Solemnity", board.actor());
            Board opponent = new Board(board.game(), board.other(), board.actor());
            addCards("Mountain", 4, opponent.actor());
            for (int count = 1; count <= 4; count++) {
                Card shock = addCardToZone("Shock", opponent.actor(), ZoneType.Hand);
                announce(opponent, ability(shock, ApiType.DealDamage), board.actor());
                int queued = board.game().getStack().size();
                while (!board.game().getStack().isEmpty()) resolve(board);
                System.out.printf("TRACE board-cost|decree-%b-%d|%d|%d|%b|%d%n",
                        solemnity, count, queued, board.actor().getLife(), decree.isInPlay(),
                        decree.isInPlay() ? decree.getCounters(CounterEnumType.DEPLETION) : 0);
            }
        }
    }

    private void runRevealCounters() {
        for (String branch : List.of("match", "miss", "decline", "departed", "top", "paid-x")) {
            Board board = fixture();
            Card host = addCard("Counterbalance", board.actor());
            Card oldTop = board.actor().getCardsIn(ZoneType.Library).getFirst();
            String topName = switch (branch) {
                case "miss", "top" -> "Island";
                case "paid-x" -> "Glorious Anthem";
                default -> "Lightning Bolt";
            };
            Card libraryCard = addCardToZone(topName, board.actor(), ZoneType.Library);
            board.game().getAction().moveToHand(oldTop, null);
            Card top = branch.equals("top") ? addCard("Sensei's Divining Top", board.actor()) : null;
            Board opponent = new Board(board.game(), board.other(), board.actor());
            board.game().getPhaseHandler().devModeSet(PhaseType.MAIN1, opponent.actor());
            addCards("Mountain", 3, opponent.actor());
            boolean paidX = branch.equals("paid-x");
            Card spell = addCardToZone(paidX ? "Banefire" : "Shock", opponent.actor(), ZoneType.Hand);
            var cast = ability(spell, ApiType.DealDamage);
            if (paidX) cast.setXManaCostPaid(2);
            announce(opponent, cast, board.actor());
            int queued = board.game().getStack().size();
            if (branch.equals("departed")) board.game().getAction().moveToHand(host, null);
            if (top != null) {
                announce(board, ability(top, ApiType.Draw), null);
                resolve(board);
                if (!board.actor().getCardsIn(ZoneType.Hand).contains(libraryCard)) {
                    throw new AssertionError("Top didn't draw the former top card");
                }
            }
            if (branch.equals("decline")) {
                Player actor = board.actor();
                actor.runWithController(() -> resolve(board), new PlayerControllerAi(board.game(), actor, actor.getLobbyPlayer()) {
                    @Override public boolean confirmTrigger(WrappedAbility ability) {
                        if (ability.getHostCard().equals(host)) return false;
                        return super.confirmTrigger(ability);
                    }
                });
            } else {
                resolve(board);
            }
            int left = board.game().getStack().size();
            while (!board.game().getStack().isEmpty()) resolve(board);
            System.out.printf("TRACE board-cost|counterbalance-%s|%d|%d|%d|%s%n",
                    branch, queued, left, board.actor().getLife(),
                    board.actor().getCardsIn(ZoneType.Library).getFirst().getName());
        }
        Board empty = fixture();
        addCard("Counterbalance", empty.actor());
        empty.game().getAction().moveToHand(empty.actor().getCardsIn(ZoneType.Library).getFirst(), null);
        Board opponent = new Board(empty.game(), empty.other(), empty.actor());
        empty.game().getPhaseHandler().devModeSet(PhaseType.MAIN1, opponent.actor());
        Card pearl = addCardToZone("Mox Pearl", opponent.actor(), ZoneType.Hand);
        announce(opponent, pearl.getFirstSpellAbility(), null);
        int queued = empty.game().getStack().size();
        resolve(empty);
        System.out.printf("TRACE board-cost|counterbalance-empty-library|%d|%d%n", queued, empty.game().getStack().size());
    }

    private void runCastCounterTokens() {
        for (String branch : List.of("dovescape-x", "dovescape-uncounterable", "dovescape-creature", "goby-reduced", "goby-opponent")) {
            Board board = fixture();
            boolean goby = branch.startsWith("goby-");
            addCard(goby ? "Grandmother Goby" : "Dovescape", board.actor());
            Board caster = branch.equals("goby-reduced") ? board : new Board(board.game(), board.other(), board.actor());
            Player player = caster.actor();
            board.game().getPhaseHandler().devModeSet(PhaseType.MAIN1, player);
            boolean xSpell = branch.equals("dovescape-x") || branch.equals("goby-reduced");
            if (xSpell) addCard("Goblin Electromancer", player);
            addCards("Mountain", xSpell ? 2 : 3, player);
            addCards("Forest", 2, player);
            String name = switch (branch) {
                case "dovescape-x", "goby-reduced" -> "Banefire";
                case "dovescape-uncounterable" -> "Volcanic Fallout";
                case "dovescape-creature" -> "Grizzly Bears";
                default -> "Shock";
            };
            Card card = addCardToZone(name, player, ZoneType.Hand);
            SpellAbility spell = card.getFirstSpellAbility();
            if (xSpell) spell.setXManaCostPaid(2);
            announce(caster, spell, spell.usesTargeting() ? caster.other() : null);
            int queued = board.game().getStack().size();
            if (queued > 1) resolve(board);
            String tokenType = goby ? "Merfolk" : "Bird";
            long tokens = player.getCardsIn(ZoneType.Battlefield).stream()
                    .filter(c -> c.isToken() && c.getType().hasSubtype(tokenType)).count();
            System.out.printf("TRACE board-cost|cast-counter-%s|%d|%d|%d%n",
                    branch, queued, board.game().getStack().size(), tokens);
        }
    }

    private void runCastTriggerTokenRules() {
        Board mutagen = fixture();
        addCard("Mona Lisa, Ever Adaptable", mutagen.actor());
        addCards("Forest", 3, mutagen.actor());
        Card spell = addCardToZone("Grizzly Bears", mutagen.actor(), ZoneType.Hand);
        announce(mutagen, spell.getFirstSpellAbility(), null);
        while (!mutagen.game().getStack().isEmpty()) resolve(mutagen);
        Card bear = mutagen.actor().getCardsIn(ZoneType.Battlefield).stream()
                .filter(c -> c.getName().equals("Grizzly Bears")).findFirst().orElseThrow();
        Card token = mutagen.actor().getCardsIn(ZoneType.Battlefield).stream()
                .filter(c -> c.isToken() && c.getType().hasSubtype("Mutagen")).findFirst().orElseThrow();
        announce(mutagen, ability(token, ApiType.PutCounter), bear);
        resolve(mutagen);
        System.out.printf("TRACE board-cost|mutagen-activate|%b|%d%n", token.isInPlay(), bear.getCounters(CounterEnumType.P1P1));

        Board drone = fixture();
        addCard("Pinnacle Emissary", drone.actor());
        Card pearl = addCardToZone("Mox Pearl", drone.actor(), ZoneType.Hand);
        announce(drone, pearl.getFirstSpellAbility(), null);
        while (!drone.game().getStack().isEmpty()) resolve(drone);
        Card blocker = drone.actor().getCardsIn(ZoneType.Battlefield).stream()
                .filter(c -> c.isToken() && c.getType().hasSubtype("Drone")).findFirst().orElseThrow();
        Card ground = addCard("Hill Giant", drone.other());
        Card flying = addCard("Air Elemental", drone.other());
        System.out.printf("TRACE board-cost|drone-blocks|%b|%b%n",
                CombatUtil.canBlock(ground, blocker), CombatUtil.canBlock(flying, blocker));
    }

    private static void resolveChain(Board board, Player chooser, GameEntity copy, List<Integer> discards) {
        chooser.runWithController(() -> resolve(board), new PlayerControllerAi(board.game(), chooser, chooser.getLobbyPlayer()) {
            @Override public boolean payCostToPreventEffect(Cost cost, SpellAbility sa, boolean alreadyPaid,
                                                             FCollectionView<Player> payers) {
                if (sa.getApi() == ApiType.CopySpellAbility) {
                    return copy != null && new CostPayment(cost, sa)
                            .payComputerCosts(getCostDecisionMaker(chooser, sa, true, "Pay for chain copy"));
                }
                return super.payCostToPreventEffect(cost, sa, alreadyPaid, payers);
            }

            @Override public boolean confirmAction(SpellAbility sa, PlayerActionConfirmMode mode, String message,
                                                    List<String> options, Card shown, Map<String, Object> params) {
                if (sa.getApi() == ApiType.CopySpellAbility) return copy != null;
                return super.confirmAction(sa, mode, message, options, shown, params);
            }

            @Override public CardCollection chooseCardsToDiscardFrom(Player who, SpellAbility sa, CardCollection valid,
                                                                     int min, int max, CardCollectionView visible) {
                if (discards == null) return super.chooseCardsToDiscardFrom(who, sa, valid, min, max, visible);
                CardCollection chosen = new CardCollection();
                for (int i : discards) chosen.add(valid.get(i));
                return chosen;
            }

            @Override public void orderAndPlaySimultaneousSa(List<SpellAbility> abilities) {
                for (SpellAbility ability : abilities) {
                    if (copy != null && ability.isCopied() && ability.isMayChooseNewTargets()) {
                        ability.resetTargets();
                        if (!ability.canTarget(copy)) throw new AssertionError("Invalid copy target " + copy);
                        ability.getTargets().add(copy);
                        ability.setMayChooseNewTargets(false);
                    }
                }
                super.orderAndPlaySimultaneousSa(abilities);
            }
        });
    }

    private void runChains() {
        Board chosen = fixture();
        addCards("Swamp", 2, chosen.actor());
        for (String name : List.of("Forest", "Island")) addCardToZone(name, chosen.actor(), ZoneType.Hand);
        for (String name : List.of("Forest", "Plains", "Mountain")) addCardToZone(name, chosen.other(), ZoneType.Hand);
        Card smog = addCardToZone("Chain of Smog", chosen.actor(), ZoneType.Hand);
        announce(chosen, ability(smog, ApiType.Discard), chosen.other());
        resolveChain(chosen, chosen.other(), chosen.actor(), List.of(0, 2));
        SpellAbility copy = chosen.game().getStack().peekAbility();
        if (copy.getActivatingPlayer() != chosen.other() || !copy.getTargets().contains(chosen.actor())) {
            throw new AssertionError("Expected the discarding player to control the copy with a new target");
        }
        System.out.printf("TRACE board-cost|smog-retarget|%d|%d|%s%n", chosen.game().getStack().size(),
                chosen.actor().getCardsIn(ZoneType.Hand).size(), chosen.other().getCardsIn(ZoneType.Hand).getFirst().getName());
        resolveChain(chosen, chosen.actor(), null, List.of(0, 1));
        System.out.printf("TRACE board-cost|smog-decline|%d|%d|%d%n", chosen.game().getStack().size(),
                graveyard(chosen.actor()), graveyard(chosen.other()));

        Board magecraft = fixture();
        magecraft.other().setLife(4, null);
        addCard("Witherbloom Apprentice", magecraft.actor());
        addCards("Swamp", 2, magecraft.actor());
        addCardToZone("Forest", magecraft.actor(), ZoneType.Hand);
        Card finisher = addCardToZone("Chain of Smog", magecraft.actor(), ZoneType.Hand);
        announce(magecraft, ability(finisher, ApiType.Discard), magecraft.actor());
        resolve(magecraft);
        if (magecraft.other().getLife() != 3) throw new AssertionError("Missing cast trigger");
        for (int copies = 1; copies <= 3; copies++) {
            resolveChain(magecraft, magecraft.actor(), magecraft.actor(), copies == 1 ? List.of(0) : List.of());
            if (magecraft.game().getStack().size() != 2) throw new AssertionError("Missing copy or magecraft trigger");
            resolve(magecraft);
            System.out.printf("TRACE board-cost|smog-magecraft-%d|%d|%d|%d%n", copies,
                    magecraft.game().getStack().size(), magecraft.actor().getLife(), magecraft.other().getLife());
        }
        if (!magecraft.game().isGameOver()) throw new AssertionError("The magecraft chain did not win");

        Board acid = fixture();
        addCards("Forest", 4, acid.actor());
        Card ring = addCard("Sol Ring", acid.actor());
        Card citadel = addCard("Darksteel Citadel", acid.other());
        Card destroy = addCardToZone("Chain of Acid", acid.actor(), ZoneType.Hand);
        announce(acid, ability(destroy, ApiType.Destroy), citadel);
        resolveChain(acid, acid.other(), ring, null);
        resolveChain(acid, acid.actor(), null, null);
        System.out.printf("TRACE board-cost|acid-indestructible|%b|%b|%d%n", citadel.isInPlay(),
                !acid.actor().getCardsIn(ZoneType.Battlefield).contains(ring), acid.game().getStack().size());

        Board plasma = fixture();
        addCards("Mountain", 2, plasma.actor());
        Card bear = addCard("Grizzly Bears", plasma.other());
        addCardToZone("Forest", plasma.other(), ZoneType.Hand);
        Card damage = addCardToZone("Chain of Plasma", plasma.actor(), ZoneType.Hand);
        announce(plasma, ability(damage, ApiType.DealDamage), bear);
        resolveChain(plasma, plasma.other(), plasma.actor(), null);
        if (plasma.game().getStack().peekAbility().getActivatingPlayer() != plasma.other()) {
            throw new AssertionError("Expected the creature's controller to create the copy");
        }
        System.out.printf("TRACE board-cost|plasma-retarget|%d|%d|%d%n", plasma.game().getStack().size(),
                plasma.actor().getLife(), graveyard(plasma.other()));
        resolveChain(plasma, plasma.actor(), null, null);
        System.out.printf("TRACE board-cost|plasma-decline|%d|%d%n", plasma.game().getStack().size(), plasma.actor().getLife());
    }

    private void runSpellCostsAndTutor() {
        record CastCase(String label, boolean controller, String name) {}
        for (CastCase c : List.of(
                new CastCase("devoid", true, "Eldrazi Skyspawner"),
                new CastCase("opponent", false, "Eldrazi Skyspawner"),
                new CastCase("bear", true, "Grizzly Bears"),
                new CastCase("myr", true, "Darksteel Myr"))) {
            Board board = fixture();
            Player caster = c.controller() ? board.actor() : board.other();
            Player opponent = c.controller() ? board.other() : board.actor();
            addCard("Eye of Ugin", board.actor());
            addCard("Tropical Island", board.actor());
            addCard("Island", board.other());
            Card card = addCardToZone(c.name(), caster, ZoneType.Hand);
            board.game().getPhaseHandler().devModeSet(PhaseType.MAIN1, caster);
            finish(board.game());
            boolean cast = tryAnnounce(new Board(board.game(), caster, opponent), card.getFirstSpellAbility(), null);
            System.out.printf("TRACE board-cost|eye-cast-%s|%b|%d%n", c.label(), cast, board.game().getStack().size());
        }

        Board search = fixture();
        Card eye = addCard("Eye of Ugin", search.actor());
        addCards("Wastes", 7, search.actor());
        addCardToZone("Grizzly Bears", search.actor(), ZoneType.Library);
        addCardToZone("Darksteel Myr", search.actor(), ZoneType.Library);
        finish(search.game());
        announce(search, ability(eye, ApiType.ChangeZone), null);
        System.out.printf("TRACE board-cost|eye-tutor-paid|%d|%d%n",
                tappedLands(search.actor()), search.game().getStack().size());
        search.game().getAction().moveToGraveyard(eye, null);
        resolve(search);
        System.out.printf("TRACE board-cost|eye-tutor-resolved|%s|%d|%d%n",
                search.actor().getCardsIn(ZoneType.Hand).getFirst().getName(),
                search.actor().getCardsIn(ZoneType.Library).size(), search.game().getStack().size());

        for (String label : List.of("controller", "opponent")) {
            Board board = fixture();
            addCard("Lodestone Golem", board.actor());
            if (label.equals("opponent")) {
                board = new Board(board.game(), board.other(), board.actor());
            }
            addCard("Forest", board.actor());
            addCard("Wastes", board.actor());
            Card bear = addCardToZone("Grizzly Bears", board.actor(), ZoneType.Hand);
            Card myr = addCardToZone("Iron Myr", board.actor(), ZoneType.Hand);
            board.game().getPhaseHandler().devModeSet(PhaseType.MAIN1, board.actor());
            finish(board.game());
            boolean castBear = tryAnnounce(board, bear.getFirstSpellAbility(), null);
            boolean castMyr = tryAnnounce(board, myr.getFirstSpellAbility(), null);
            System.out.printf("TRACE board-cost|lodestone-%s|%b|%b|%d%n",
                    label, castBear, castMyr, board.game().getStack().size());
        }
    }

    private static String names(Player player, ZoneType zone) {
        return String.join(",", player.getCardsIn(zone).stream().map(Card::getName).sorted().toList());
    }

    private static void thoughtKnotState(Board board, String mode, String step) {
        Player opponent = board.other();
        System.out.printf("TRACE board-cost|seer-%s-%s|%d|%s|%s|%d%n", mode, step,
                board.game().getStack().size(), names(opponent, ZoneType.Hand),
                names(opponent, ZoneType.Exile), opponent.getCardsIn(ZoneType.Library).size());
    }

    private static void moveSeer(Board board, Card seer, String mode) {
        Game game = board.game();
        ZoneType zone = switch (mode) {
            case "hand", "land-only" -> ZoneType.Hand;
            case "graveyard" -> ZoneType.Graveyard;
            default -> ZoneType.Exile;
        };
        game.copyLastState();
        var changes = new CardZoneTable(game.getLastStateBattlefield(), game.getLastStateGraveyard());
        var params = AbilityKey.newMap();
        AbilityKey.addCardZoneTableParams(params, changes);
        game.getAction().moveTo(zone, seer, null, params);
        changes.triggerChangesZoneAll(game, null);
        finish(game);
    }

    private void runThoughtKnotSeer() {
        for (String mode : List.of("hand", "graveyard", "exile", "early", "land-only")) {
            Board board = fixture();
            board.game().setStartingPlayer(board.actor());
            board.game().setAge(GameStage.Play);
            addCards("Wastes", 4, board.actor());
            addCardToZone("Forest", board.other(), ZoneType.Hand);
            if (!mode.equals("land-only")) {
                addCardToZone("Lightning Bolt", board.other(), ZoneType.Hand);
            }
            Card cast = addCardToZone("Thought-Knot Seer", board.actor(), ZoneType.Hand);
            finish(board.game());
            announce(board, cast.getFirstSpellAbility(), null);
            resolve(board);
            Card seer = board.actor().getCreaturesInPlay().getFirst();
            thoughtKnotState(board, mode, "entered");
            if (mode.equals("early")) {
                moveSeer(board, seer, mode);
                resolve(board);
                thoughtKnotState(board, mode, "draw-before-exile");
            }
            resolve(board);
            thoughtKnotState(board, mode, "revealed");
            if (!mode.equals("early")) {
                moveSeer(board, seer, mode);
                resolve(board);
            }
            thoughtKnotState(board, mode, "finished");
        }
    }

    private static void mycospawnState(Board board, String mode, String step) {
        String ourField = names(board.actor(), ZoneType.Battlefield);
        System.out.printf("TRACE board-cost|mycospawn-%s-%s|%d|%b|%b|%b|%d%n", mode, step,
                board.game().getStack().size(), ourField.contains("Wasteland"), ourField.contains("Sowing Mycospawn"),
                board.other().getCardsIn(ZoneType.Battlefield).stream().anyMatch(card -> card.getName().equals("Island")),
                board.actor().getCardsIn(ZoneType.Library).size());
    }

    private void runMycospawn() {
        for (String mode : List.of("unkicked", "kicked", "countered")) {
            Board board = fixture();
            Game game = board.game();
            game.setStartingPlayer(board.actor());
            game.setAge(GameStage.Play);
            addCard("Forest", board.actor());
            addCards("Wastes", 5, board.actor());
            addCard("Island", board.other());
            addCard("Grizzly Bears", board.other());
            board.actor().getZone(ZoneType.Library).removeAllCards(true);
            addCardToZone("Grizzly Bears", board.actor(), ZoneType.Library);
            addCardToZone("Wasteland", board.actor(), ZoneType.Library);
            if (mode.equals("countered")) {
                addCard("Mox Sapphire", board.other());
            }
            Card host = addCardToZone("Sowing Mycospawn", board.actor(), ZoneType.Hand);
            SpellAbility cast = host.getFirstSpellAbility();
            cast.setActivatingPlayer(board.actor());
            boolean kicked = !mode.equals("unkicked");
            if (kicked) {
                var costs = GameActionUtil.getOptionalCostValues(cast).stream()
                        .filter(cost -> cost.getType() == OptionalCost.Kicker1).toList();
                if (costs.isEmpty()) throw new AssertionError("missing Mycospawn kicker");
                cast = GameActionUtil.addOptionalCosts(cast, costs);
            }
            finish(game);
            announce(board, cast, null);
            mycospawnState(board, mode, "cast");
            if (mode.equals("countered")) {
                SpellAbility creature = StreamSupport.stream(game.getStack().spliterator(), false)
                        .map(instance -> instance.getSpellAbility())
                        .filter(sa -> sa.isSpell() && sa.getHostCard().getName().equals("Sowing Mycospawn"))
                        .findFirst().orElseThrow();
                SpellAbility counter = addCardToZone("Counterspell", board.other(), ZoneType.Hand).getFirstSpellAbility();
                counter.setActivatingPlayer(board.other());
                if (!((PlayerControllerAi) board.other().getController()).playWithRollback(counter,
                        ability -> ability.getTargets().add(creature))) {
                    throw new AssertionError("Could not counter Mycospawn");
                }
                resolve(board);
                mycospawnState(board, mode, "counter");
            }
            if (kicked) {
                resolve(board);
                mycospawnState(board, mode, "exile");
            }
            resolve(board);
            mycospawnState(board, mode, "search");
            if (!game.getStack().isEmpty()) {
                resolve(board);
            }
            mycospawnState(board, mode, "finished");
        }
    }

    private static boolean hasPermanent(Player player, String name) {
        return player.getCardsIn(ZoneType.Battlefield).stream().anyMatch(card -> card.getName().equals(name));
    }

    private static void wastescapeState(Board board, String mode, String step) {
        System.out.printf("TRACE board-cost|wastescape-%s-%s|%d|%b|%b|%b|%b|%b%n", mode, step,
                board.game().getStack().size(), hasPermanent(board.actor(), "Wastescape Battlemage"),
                hasPermanent(board.other(), "Sol Ring"), hasPermanent(board.other(), "Grizzly Bears"),
                names(board.other(), ZoneType.Exile).contains("Sol Ring"),
                names(board.other(), ZoneType.Hand).contains("Grizzly Bears"));
    }

    private void runWastescape() {
        for (String mode : List.of("none", "green", "blue", "both", "countered")) {
            Board board = fixture();
            Game game = board.game();
            game.setStartingPlayer(board.actor());
            game.setAge(GameStage.Play);
            addCard("Forest", board.actor());
            addCard("Island", board.actor());
            addCards("Wastes", 3, board.actor());
            addCard("Sol Ring", board.actor());
            addCard("Sol Ring", board.other());
            addCard("Grizzly Bears", board.other());
            boolean countered = mode.equals("countered");
            if (countered) {
                addCards("Island", 2, board.other());
            }
            Card host = addCardToZone("Wastescape Battlemage", board.actor(), ZoneType.Hand);
            SpellAbility cast = host.getFirstSpellAbility();
            cast.setActivatingPlayer(board.actor());
            boolean first = mode.equals("green") || mode.equals("both") || countered;
            boolean second = mode.equals("blue") || mode.equals("both") || countered;
            var costs = GameActionUtil.getOptionalCostValues(cast).stream()
                    .filter(cost -> first && cost.getType() == OptionalCost.Kicker1
                            || second && cost.getType() == OptionalCost.Kicker2).toList();
            if (costs.size() != (first ? 1 : 0) + (second ? 1 : 0)) throw new AssertionError("missing Battlemage kicker");
            if (!costs.isEmpty()) {
                cast = GameActionUtil.addOptionalCosts(cast, costs);
            }
            finish(game);
            announce(board, cast, null);
            wastescapeState(board, mode, "cast");
            if (countered) {
                SpellAbility creature = StreamSupport.stream(game.getStack().spliterator(), false)
                        .map(instance -> instance.getSpellAbility())
                        .filter(sa -> sa.isSpell() && sa.getHostCard().getName().equals("Wastescape Battlemage"))
                        .findFirst().orElseThrow();
                SpellAbility counter = addCardToZone("Counterspell", board.other(), ZoneType.Hand).getFirstSpellAbility();
                counter.setActivatingPlayer(board.other());
                if (!((PlayerControllerAi) board.other().getController()).playWithRollback(counter,
                        ability -> ability.getTargets().add(creature))) {
                    throw new AssertionError("Could not counter Battlemage");
                }
                resolve(board);
                wastescapeState(board, mode, "counter");
            }
            if (second) {
                resolve(board);
                wastescapeState(board, mode, "bounce");
            }
            if (first) {
                resolve(board);
                wastescapeState(board, mode, "exile");
            }
            if (!game.getStack().isEmpty()) {
                resolve(board);
            }
            wastescapeState(board, mode, "finished");
        }
    }

    private static long spawns(Player player) {
        return player.getCardsIn(ZoneType.Battlefield).stream()
                .filter(c -> c.isToken() && c.getType().hasSubtype("Spawn")).count();
    }

    private static boolean exiled(Player player, String name) {
        return player.getCardsIn(ZoneType.Exile).stream().anyMatch(c -> c.getName().equals(name));
    }

    private static void kozilekState(Board board, String scenario, String step) {
        System.out.printf("TRACE board-cost|kozilek-%s-%s|%d|%d|%d|%d|%d|%b|%b|%b%n",
                scenario, step, board.game().getStack().size(), spawns(board.actor()),
                spawns(board.other()), board.other().getCardsIn(ZoneType.Hand).size(),
                board.other().getCardsIn(ZoneType.Library).size(), exiled(board.other(), "Ornithopter"),
                exiled(board.actor(), "Forest"), exiled(board.other(), "Mountain"));
    }

    private void runKozilek() {
        for (String scenario : List.of("spawn-scry", "same-player", "two-exiles", "zero", "one-left")) {
            Board board = fixture();
            addCards("Wastes", 4, board.actor());
            Card ornithopter = addCard("Ornithopter", board.other());
            addCard("Grizzly Bears", board.other());
            addCard("Hill Giant", board.other());
            Card forest = addCardToZone("Forest", board.actor(), ZoneType.Graveyard);
            Card mountain = addCardToZone("Mountain", board.other(), ZoneType.Graveyard);
            var cast = addCardToZone("Kozilek's Command", board.actor(), ZoneType.Hand).getFirstSpellAbility();
            var selected = switch (scenario) {
                case "spawn-scry", "same-player" -> List.of(1, 0);
                case "two-exiles" -> List.of(3, 2);
                case "zero" -> List.of(3, 1);
                case "one-left" -> List.of(0, 2);
                default -> throw new AssertionError(scenario);
            };
            int x = scenario.equals("zero") ? 0 : 2;
            cast.setActivatingPlayer(board.actor());
            cast.setXManaCostPaid(x);
            finish(board.game());
            if (!((PlayerControllerAi) board.actor().getController()).playWithRollback(cast, a -> {
                a.setXManaCostPaid(x);
                a.setSubAbility(null);
                var options = a.getAdditionalAbilityList("Choices");
                var modes = new ArrayList<forge.game.spellability.AbilitySub>();
                for (int i : selected) {
                    var mode = options.get(i);
                    mode.setSVar("CharmOrder", Integer.toString(i + 1));
                    modes.add(mode);
                }
                CharmEffect.chainAbilities(a, modes);
                for (SpellAbility mode = a.getSubAbility(); mode != null; mode = mode.getSubAbility()) {
                    if (!mode.usesTargeting()) continue;
                    mode.resetTargets();
                    switch (mode.getApi()) {
                        case Token -> mode.getTargets().add(scenario.equals("spawn-scry") ? board.actor() : board.other());
                        case Scry -> mode.getTargets().add(board.other());
                        case ChangeZone -> {
                            if (mode.getParam("Origin").equals("Battlefield")) {
                                mode.getTargets().add(ornithopter);
                            } else if (x != 0) {
                                mode.getTargets().add(forest);
                                mode.getTargets().add(mountain);
                            }
                        }
                        default -> throw new AssertionError(mode.getApi());
                    }
                }
            })) throw new AssertionError("Could not cast Kozilek's Command for " + scenario);
            finish(board.game());
            kozilekState(board, scenario, "cast");
            if (scenario.equals("one-left")) board.game().getAction().moveToHand(ornithopter, null);
            resolve(board);
            kozilekState(board, scenario, "resolved");
        }
    }

    private static void metamorphState(Board board, String scenario, String step, int physicalId) {
        var c = board.game().findById(physicalId);
        System.out.printf("TRACE board-cost|metamorph-%s-%s|%s|%s|%b|%b|%b|%d|%d|%d%n",
                scenario, step, c.getName(), c.getZone().getZoneType(), c.isArtifact(),
                c.isCreature(), c.isLand(), c.getCMC(), board.actor().getLife(), board.game().getStack().size());
    }

    private void runMetamorph() {
        for (String scenario : List.of("creature", "artifact", "artifact-land", "empty")) {
            Board board = fixture();
            addCards("Wastes", 3, board.actor());
            addCard("Plains", board.other());
            switch (scenario) {
                case "creature" -> addCard("Slippery Bogle", board.other());
                case "artifact" -> {
                    addCard("Island", board.actor());
                    addCard("Sol Ring", board.other());
                }
                case "artifact-land" -> addCard("Darksteel Citadel", board.other());
                default -> { }
            }
            var original = addCardToZone("Phyrexian Metamorph", board.actor(), ZoneType.Hand);
            finish(board.game());
            announce(board, original.getFirstSpellAbility(), null);
            resolve(board);
            if (scenario.equals("empty")) {
                metamorphState(board, scenario, "declined", original.getId());
                continue;
            }
            metamorphState(board, scenario, "entry", original.getId());
            if (scenario.equals("creature")) {
                addCards("Wastes", 3, board.actor());
                var steel = addCardToZone("Sculpting Steel", board.actor(), ZoneType.Hand);
                announce(board, steel.getFirstSpellAbility(), null);
                resolve(board);
                metamorphState(board, scenario, "copy-again", steel.getId());
            }
            board.game().getAction().moveToHand(board.game().findById(original.getId()), null);
            finish(board.game());
            metamorphState(board, scenario, "returned", original.getId());
        }
    }

    private void runMirrormade() {
        Board positive = fixture();
        addCard("Forest", positive.actor());
        addCards("Island", 3, positive.actor());
        Card bogle = addCard("Slippery Bogle", positive.actor());
        var rancor = addCardToZone("Rancor", positive.actor(), ZoneType.Hand);
        finish(positive.game());
        announce(positive, rancor.getFirstSpellAbility(), bogle);
        resolve(positive);
        var mirror = addCardToZone("Mirrormade", positive.actor(), ZoneType.Hand);
        announce(positive, mirror.getFirstSpellAbility(), null);
        resolve(positive);
        mirror = positive.game().findById(mirror.getId());
        if (!bogle.equals(mirror.getAttachedTo())) throw new AssertionError("Mirrormade did not attach");
        System.out.printf("TRACE board-cost|copy-aura-attached|%s|%d|%d%n",
                mirror.getName(), bogle.getNetPower(), positive.game().getStack().size());

        Board negative = fixture();
        addCards("Island", 3, negative.actor());
        addCards("Island", 2, negative.other());
        Card bear = addCard("Grizzly Bears", negative.other());
        negative.game().getPhaseHandler().devModeSet(PhaseType.MAIN1, negative.other());
        var cartouche = addCardToZone("Cartouche of Knowledge", negative.other(), ZoneType.Hand);
        finish(negative.game());
        announce(new Board(negative.game(), negative.other(), negative.actor()),
                cartouche.getFirstSpellAbility(), bear);
        resolve(negative);
        resolve(negative);
        negative.game().getPhaseHandler().devModeSet(PhaseType.MAIN1, negative.actor());
        mirror = addCardToZone("Mirrormade", negative.actor(), ZoneType.Hand);
        announce(negative, mirror.getFirstSpellAbility(), null);
        resolve(negative);
        mirror = negative.game().findById(mirror.getId());
        if (!mirror.isInZone(ZoneType.Graveyard)) throw new AssertionError("Mirrormade with no legal attachment");
        System.out.printf("TRACE board-cost|copy-aura-no-attachment|%s|%d|%d%n",
                mirror.getName(), negative.actor().getCardsIn(ZoneType.Hand).size(), negative.game().getStack().size());
    }

    public static void main(String[] args) {
        try {
            BoardCostTrace trace = new BoardCostTrace();
            trace.initializeModel();
            trace.run();
            trace.runKeywordPumps();
            trace.runActivationLimits();
            trace.runBoast();
            trace.runCounterTransfer();
            trace.runGroupDrawDiscard();
            trace.runCastCounters();
            trace.runRevealCounters();
            trace.runCastCounterTokens();
            trace.runCastTriggerTokenRules();
            trace.runChains();
            trace.runDevotedDruid();
            trace.runSpellCostsAndTutor();
            trace.runThoughtKnotSeer();
            trace.runMycospawn();
            trace.runWastescape();
            trace.runKozilek();
            trace.runMetamorph();
            trace.runMirrormade();
        } catch (Throwable problem) {
            problem.printStackTrace();
            System.exit(1);
        }
    }
}
