package forge.ai.simulation;

import forge.ai.ComputerUtil;
import forge.ai.PlayerControllerAi;
import forge.game.Game;
import forge.game.GameEntity;
import forge.game.GameEntityCounterTable;
import forge.game.ability.AbilityKey;
import forge.game.ability.ApiType;
import forge.game.card.Card;
import forge.game.card.CardCollection;
import forge.game.card.CardDamageTable;
import forge.game.card.CounterEnumType;
import forge.game.phase.PhaseType;
import forge.game.player.DelayedReveal;
import forge.game.player.Player;
import forge.game.replacement.ReplacementEffect;
import forge.game.replacement.ReplacementType;
import forge.game.spellability.SpellAbility;
import forge.game.trigger.TriggerType;
import forge.game.zone.ZoneType;
import java.util.List;
import java.util.stream.Collectors;

public final class LifeGainTrace extends SimulationTest {
    private static final String ANGEL = "Angel of Vitality";
    private static final String BOON = "Boon Reflection";
    private static final String RAIN = "Rain of Gore";
    private static final String REMEDY = "Tainted Remedy";
    private static final String VORTEX = "Sulfuric Vortex";
    private static final String AJANI = "Ajani's Pridemate";
    private static final String FIRE = "Punishing Fire";
    private static final String LICH = "Nefarious Lich";
    private static final String WUMPUS = "Thrashing Wumpus";
    private static final String BLOOD = "Exquisite Blood";
    private static final String BOND = "Sanguine Bond";
    private static final String FEEDER = "Spike Feeder";
    private static final String THUNE = "Archangel of Thune";

    private record Board(Game game, Player actor, Player other) {}

    private Board fixture(List<String> own, List<String> opposite) {
        return fixture(own, opposite, 10);
    }

    private Board fixture(List<String> own, List<String> opposite, int librarySize) {
        Game game = initAndCreateGame();
        Player actor = game.getPlayers().get(1);
        Player other = game.getPlayers().get(0);
        actor.setTeam(1);
        other.setTeam(0);
        for (Player player : List.of(actor, other)) {
            player.setLife(20, null);
            for (int i = 0; i < librarySize; i++) addCardToZone("Island", player, ZoneType.Library);
        }
        for (String card : own) addCard(card, actor);
        for (String card : opposite) addCard(card, other);
        game.getPhaseHandler().devModeSet(PhaseType.MAIN1, actor);
        finish(game);
        return new Board(game, actor, other);
    }

    private static Card find(Player player, String name) {
        return player.getCardsIn(ZoneType.Battlefield).stream()
                .filter(card -> card.getName().equals(name)).findFirst().orElseThrow();
    }

    private static void finish(Game game) {
        game.getAction().checkStateEffects(true);
        while (game.getStack().addAllTriggeredAbilitiesToStack()) {
            // Announcement can add more triggered abilities.
        }
    }

    private static void checkpoint(Board board, String label, String stage) {
        Player actor = board.actor();
        var battlefield = actor.getCardsIn(ZoneType.Battlefield);
        int counters = battlefield.stream().filter(card -> card.getName().equals(AJANI))
                .findFirst().map(card -> card.getCounters(CounterEnumType.P1P1)).orElse(0);
        int power = battlefield.stream().filter(card -> card.getName().equals(ANGEL))
                .findFirst().map(Card::getNetPower).orElse(0);
        System.out.printf("TRACE life-gain|%s|%s|%d|%d|%d|%d|%d|%d%n", label, stage,
                actor.getLife(), board.other().getLife(), board.game().getStack().size(),
                actor.getCardsIn(ZoneType.Hand).size(), counters, power);
    }

    private static void chooseBoonFirst(Board board) {
        Player actor = board.actor();
        Card boon = find(actor, BOON);
        actor.dangerouslySetController(new PlayerControllerAi(board.game(), actor, actor.getLobbyPlayer()) {
            @Override
            public ReplacementEffect chooseSingleReplacementEffect(List<ReplacementEffect> choices) {
                for (ReplacementEffect choice : choices) {
                    if (choice.getMode() == ReplacementType.GainLife && choice.getHostCard().equals(boon)) {
                        return choice;
                    }
                }
                return super.chooseSingleReplacementEffect(choices);
            }
        });
    }

    private static void gain(Board board, int amount) {
        board.actor().gainLife(amount, null, null);
        finish(board.game());
    }

    private static void resolve(Game game) {
        while (!game.getStack().isEmpty()) {
            game.getStack().resolveStack();
            finish(game);
        }
    }

    private static void announce(Player actor, SpellAbility spell, GameEntity target) {
        spell.setActivatingPlayer(actor);
        if (!((PlayerControllerAi) actor.getController()).playWithRollback(spell, action -> {
            if (target != null) action.getTargets().add(target);
        })) {
            throw new AssertionError("Could not play " + spell);
        }
        finish(actor.getGame());
    }

    private static void play(Player actor, SpellAbility spell, GameEntity target) {
        announce(actor, spell, target);
        resolve(actor.getGame());
    }

    private void cast(Board board, String name, GameEntity target) {
        Player actor = board.actor();
        var spell = addCardToZone(name, actor, ZoneType.Hand).getFirstSpellAbility();
        play(actor, spell, target);
    }

    private void shock(Board board) {
        var spell = addCardToZone("Shock", board.other(), ZoneType.Hand).getFirstSpellAbility();
        play(board.other(), spell, board.actor());
    }

    private static void lichCheckpoint(Board board, String stage) {
        Player player = board.actor();
        String result = player.hasWon() ? "one" : board.other().hasWon() ? "two" : "playing";
        System.out.printf("TRACE life-gain|lich|%s|%d|%d|%d|%d|%d|%d|%s%n", stage, player.getLife(),
                board.other().getLife(), player.getCardsIn(ZoneType.Hand).size(), player.getCardsIn(ZoneType.Graveyard).size(),
                player.getCardsIn(ZoneType.Exile).size(), board.game().getStack().size(), result);
    }

    private void runLich() {
        for (int count : List.of(1, 2)) {
            Board board = fixture(List.of(LICH), List.of("Mountain"));
            addCardToZone("Swamp", board.actor(), ZoneType.Graveyard);
            if (count == 2) addCardToZone("Island", board.actor(), ZoneType.Graveyard);
            shock(board);
            lichCheckpoint(board, count == 1 ? "short-graveyard" : "enough-cards");
        }

        Board shield = fixture(List.of(LICH, "Samite Healer"), List.of("Mountain"));
        addCardToZone("Forest", shield.actor(), ZoneType.Graveyard);
        addCardToZone("Island", shield.actor(), ZoneType.Graveyard);
        Player protectedPlayer = shield.actor();
        protectedPlayer.dangerouslySetController(new PlayerControllerAi(shield.game(), protectedPlayer, protectedPlayer.getLobbyPlayer()) {
            @Override
            public ReplacementEffect chooseSingleReplacementEffect(List<ReplacementEffect> choices) {
                if (choices.stream().anyMatch(effect -> effect.getHostCard().getName().equals(LICH))) {
                    for (ReplacementEffect choice : choices) {
                        if (!choice.getHostCard().getName().equals(LICH)) return choice;
                    }
                }
                return super.chooseSingleReplacementEffect(choices);
            }

            @Override
            public Card chooseSingleCardForZoneChange(ZoneType destination, List<ZoneType> origin,
                    SpellAbility ability, CardCollection cards, DelayedReveal reveal,
                    String prompt, boolean optional, Player decider) {
                if (ability.getHostCard().getName().equals(LICH)) {
                    return cards.stream().filter(card -> card.getName().equals("Island")).findFirst().orElseThrow();
                }
                return super.chooseSingleCardForZoneChange(destination, origin, ability, cards, reveal, prompt, optional, decider);
            }
        });
        var prevent = find(shield.actor(), "Samite Healer").getSpellAbilities().stream()
                .filter(ability -> ability.getApi() == ApiType.PreventDamage).findFirst().orElseThrow();
        play(shield.actor(), prevent, shield.actor());
        shock(shield);
        if (!shield.actor().getCardsIn(ZoneType.Exile).get(0).getName().equals("Island")) {
            throw new AssertionError("The chosen card did not reach exile");
        }
        lichCheckpoint(shield, "after-prevention");

        Board unpreventable = fixture(List.of(LICH, "Mountain", "Mountain"), List.of("Mountain"));
        addCardToZone("Forest", unpreventable.actor(), ZoneType.Graveyard);
        cast(unpreventable, "Flaring Pain", null);
        shock(unpreventable);
        lichCheckpoint(unpreventable, "unpreventable");

        Board gone = fixture(List.of(LICH), List.of("Island", "Island"));
        var bounce = addCardToZone("Disperse", gone.other(), ZoneType.Hand).getFirstSpellAbility();
        announce(gone.other(), bounce, find(gone.actor(), LICH));
        gone.game().getStack().resolveStack();
        finish(gone.game());
        lichCheckpoint(gone, "leaves");
        resolve(gone.game());
        lichCheckpoint(gone, "left-and-lost");

        Board batch = fixture(List.of(LICH, WUMPUS, "Laboratory Maniac", "Plains", "Swamp"), List.of());
        addCardToZone("Forest", batch.actor(), ZoneType.Graveyard);
        Card wumpus = find(batch.actor(), WUMPUS);
        cast(batch, "Lifelink", wumpus);
        activateSweep(batch.actor(), wumpus);
        lichCheckpoint(batch, "lifelink-draws");

        Board empty = fixture(List.of(LICH, WUMPUS, "Laboratory Maniac", "Plains", "Swamp"), List.of(), 0);
        Card host = find(empty.actor(), WUMPUS);
        cast(empty, "Lifelink", host);
        activateSweep(empty.actor(), host);
        if (empty.actor().hasWon() || !empty.other().hasWon() || !empty.actor().getCardsIn(ZoneType.Hand).isEmpty()) {
            throw new AssertionError("Expected the Lich's controller to lose before drawing");
        }
        System.out.printf("Nefarious Lich replay with Lifelink attached: controllerWon=%b opponentWon=%b hand=%d%n",
                empty.actor().hasWon(), empty.other().hasWon(), empty.actor().getCardsIn(ZoneType.Hand).size());
    }

    private static void activateSweep(Player player, Card source) {
        var sweep = source.getSpellAbilities().stream().filter(ability -> ability.getApi() == ApiType.DamageAll)
                .findFirst().orElseThrow();
        play(player, sweep, null);
    }

    private static String creatureDamage(Player player) {
        return player.getCardsIn(ZoneType.Battlefield).stream().filter(Card::isCreature)
                .map(card -> card.getName() + ":" + card.getDamage()).collect(Collectors.joining(","));
    }

    private static void sweepCheckpoint(Board board, String stage) {
        System.out.printf("TRACE life-gain|sweep|%s|%d|%d|%s|%s%n", stage, board.actor().getLife(),
                board.other().getLife(), creatureDamage(board.actor()), creatureDamage(board.other()));
    }

    private void runSweeps() {
        Board filtered = fixture(List.of("Hammerfist Giant"), List.of("Serra Angel", "Grizzly Bears"));
        activateSweep(filtered.actor(), find(filtered.actor(), "Hammerfist Giant"));
        sweepCheckpoint(filtered, "ground-and-players");

        Board players = fixture(List.of("Spear Spewer"), List.of("Grizzly Bears"));
        activateSweep(players.actor(), find(players.actor(), "Spear Spewer"));
        sweepCheckpoint(players, "players-only");

        Board lastKnown = fixture(List.of("Bloodfire Colossus", "Plains", "Mountain"), List.of("Grizzly Bears"));
        Card host = find(lastKnown.actor(), "Bloodfire Colossus");
        cast(lastKnown, "Lifelink", host);
        activateSweep(lastKnown.actor(), host);
        sweepCheckpoint(lastKnown, "sacrificed-with-lifelink");
    }

    private void run() {
        for (String label : List.of("default", "double-first")) {
            Board board = fixture(List.of(ANGEL, BOON, AJANI), List.of());
            if (label.equals("double-first")) chooseBoonFirst(board);
            gain(board, 3);
            checkpoint(board, label, "gained");
            resolve(board.game());
            checkpoint(board, label, "resolved");
        }
        Board doubles = fixture(List.of(BOON, BOON), List.of(BOON));
        gain(doubles, 2);
        checkpoint(doubles, "multiple-doubles", "gained");

        for (String label : List.of("lose", "double-then-lose", "prevent")) {
            Board board = fixture(List.of(BOON, AJANI),
                    label.equals("prevent") ? List.of(REMEDY, VORTEX) : List.of(REMEDY));
            addCardToZone(FIRE, board.other(), ZoneType.Graveyard);
            finish(board.game());
            if (label.equals("double-then-lose")) chooseBoonFirst(board);
            gain(board, 3);
            checkpoint(board, label, "settled");
        }

        Board spell = fixture(List.of(RAIN, "Plains", "Wastes", "Wastes"), List.of());
        gain(spell, 1);
        checkpoint(spell, "rain", "no-ability");
        cast(spell, "Revitalize", null);
        checkpoint(spell, "rain", "spell");

        Board talisman = fixture(List.of("Pristine Talisman"), List.of(RAIN));
        var mana = find(talisman.actor(), "Pristine Talisman").getManaAbilities().get(0);
        mana.setActivatingPlayer(talisman.actor());
        if (!ComputerUtil.playNoStack(talisman.actor(), mana, talisman.game(), false)) {
            throw new AssertionError("Could not activate Pristine Talisman");
        }
        finish(talisman.game());
        checkpoint(talisman, "rain", "mana-ability");

        for (String label : List.of("own-target", "opposing-target")) {
            Board board = fixture(List.of(RAIN, "Plains", "Grizzly Bears"), List.of("Grizzly Bears"));
            Player recipient = label.equals("own-target") ? board.actor() : board.other();
            cast(board, "Swords to Plowshares", find(recipient, "Grizzly Bears"));
            checkpoint(board, "rain", label);
        }

        Board combat = fixture(List.of("Vampire Nighthawk", BOON), List.of(RAIN));
        var damage = new CardDamageTable();
        damage.put(find(combat.actor(), "Vampire Nighthawk"), combat.other(), 2);
        combat.game().getAction().dealDamage(true, damage, new CardDamageTable(), new GameEntityCounterTable(), null);
        finish(combat.game());
        checkpoint(combat, "rain", "lifelink");

        for (int incoming : List.of(4, 5)) {
            Board board = fixture(List.of("Doctor Strange, Surgeon", "Grizzly Bears"), List.of());
            board.actor().setStartingLife(40);
            board.other().setStartingLife(40);
            gain(board, incoming);
            board.game().getPhaseHandler().devModeSet(PhaseType.COMBAT_BEGIN, board.actor());
            finish(board.game());
            board.game().getTriggerHandler().runTrigger(TriggerType.Phase, AbilityKey.mapFromPlayer(board.actor()), false);
            finish(board.game());
            checkpoint(board, "surgeon", incoming == 4 ? "lower" : "threshold");
            resolve(board.game());
            Card bear = find(board.actor(), "Grizzly Bears");
            System.out.printf("TRACE life-gain|surgeon|stats-%d|%d|%b%n",
                    incoming, bear.getNetPower(), bear.hasKeyword("Vigilance"));
        }

        for (String label : List.of("draw-first", "double-then-draw")) {
            Board board = fixture(List.of(BOON, AJANI, "Nefarious Lich"), List.of());
            addCardToZone(FIRE, board.other(), ZoneType.Graveyard);
            finish(board.game());
            if (label.equals("double-then-draw")) chooseBoonFirst(board);
            gain(board, 2);
            checkpoint(board, label, "settled");
        }
    }

    private void runLifeChanges() {
        Board combo = fixture(List.of(BLOOD, BOND, "Mountain"), List.of());
        var bolt = addCardToZone("Lightning Bolt", combo.actor(), ZoneType.Hand).getFirstSpellAbility();
        announce(combo.actor(), bolt, combo.other());
        for (String stage : List.of("damage", "gain", "loss")) {
            combo.game().getStack().resolveStack();
            finish(combo.game());
            checkpoint(combo, "blood-bond", stage);
        }
        for (int i = 0; i < 30 && !combo.game().isGameOver() && !combo.game().getStack().isEmpty(); i++) {
            combo.game().getStack().resolveStack();
            finish(combo.game());
        }
        System.out.printf("TRACE life-gain|blood-bond|finished|%d|%d|%b%n",
                combo.actor().getLife(), combo.other().getLife(), combo.actor().hasWon());

        Board source = fixture(List.of(BOND, BOON), List.of());
        gain(source, 3);
        source.game().getAction().moveToHand(find(source.actor(), BOND), null);
        finish(source.game());
        resolve(source.game());
        checkpoint(source, "life-loss", "source-left");

        Board protection = fixture(List.of(BOND), List.of("Plains", "Plains", "Plains"));
        gain(protection, 3);
        var spell = addCardToZone("Teferi's Protection", protection.other(), ZoneType.Hand).getFirstSpellAbility();
        play(protection.other(), spell, null);
        checkpoint(protection, "life-loss", "protection");
    }

    private static SpellAbility activated(Card source, ApiType api) {
        return source.getSpellAbilities().stream().filter(ability -> ability.getApi() == api)
                .findFirst().orElseThrow();
    }

    private void runCounterLife() {
        Board combo = fixture(List.of(THUNE, "Grizzly Bears", "Forest", "Forest", "Forest"),
                List.of("Grizzly Bears"));
        cast(combo, FEEDER, null);
        Card spike = find(combo.actor(), FEEDER);
        Card thune = find(combo.actor(), THUNE);
        Card ally = find(combo.actor(), "Grizzly Bears");
        Card enemy = find(combo.other(), "Grizzly Bears");
        for (int repetition = 1; repetition <= 3; repetition++) {
            play(combo.actor(), activated(spike, ApiType.GainLife), null);
            System.out.printf("TRACE life-gain|spike-thune|%d|%d|%d|%d|%d|%d%n", repetition,
                    combo.actor().getLife(), spike.getCounters(CounterEnumType.P1P1),
                    thune.getCounters(CounterEnumType.P1P1), ally.getCounters(CounterEnumType.P1P1),
                    enemy.getCounters(CounterEnumType.P1P1));
        }

        Board replacement = fixture(List.of(THUNE, "Grizzly Bears", "Hardened Scales", "Mind Stone"), List.of());
        gain(replacement, 3);
        replacement.game().getAction().moveToHand(find(replacement.actor(), "Grizzly Bears"), null);
        Card giant = addCard("Hill Giant", replacement.actor());
        Card opposingBear = addCard("Grizzly Bears", replacement.other());
        finish(replacement.game());
        resolve(replacement.game());
        System.out.printf("TRACE life-gain|spike-thune|replacement|%d|%d|%d|%d%n", replacement.actor().getLife(),
                find(replacement.actor(), THUNE).getCounters(CounterEnumType.P1P1),
                giant.getCounters(CounterEnumType.P1P1), opposingBear.getCounters(CounterEnumType.P1P1));

        for (boolean targetSelf : List.of(false, true)) {
            Board last = fixture(List.of("Forest", "Forest", "Forest", "Forest", "Forest", "Grizzly Bears"), List.of());
            cast(last, FEEDER, null);
            Card source = find(last.actor(), FEEDER);
            Card bear = find(last.actor(), "Grizzly Bears");
            play(last.actor(), activated(source, ApiType.GainLife), null);
            announce(last.actor(), activated(source, ApiType.PutCounter), targetSelf ? source : bear);
            boolean died = last.actor().getCardsIn(ZoneType.Graveyard).stream().anyMatch(card -> card.getName().equals(FEEDER));
            resolve(last.game());
            System.out.printf("TRACE life-gain|spike-thune|last-%b|%b|%d%n", targetSelf, died,
                    bear.getCounters(CounterEnumType.P1P1));
        }
    }

    public static void main(String[] args) {
        try {
            var trace = new LifeGainTrace();
            trace.initializeModel();
            trace.run();
            trace.runLich();
            trace.runSweeps();
            trace.runLifeChanges();
            trace.runCounterLife();
        } catch (Throwable problem) {
            problem.printStackTrace();
            System.exit(1);
        }
    }
}
