package forge.ai.simulation;

import forge.ai.ComputerUtil;
import forge.ai.PlayerControllerAi;
import forge.game.Game;
import forge.game.ability.AbilityKey;
import forge.game.ability.AbilityUtils;
import forge.game.card.Card;
import forge.game.card.CounterEnumType;
import forge.game.phase.PhaseType;
import forge.game.player.Player;
import forge.game.spellability.SpellAbility;
import forge.game.zone.ZoneType;
import java.util.List;

public final class ManaLifeTrace extends SimulationTest {
    private record Direct(String label, String host, String output, String color, String own, String other) {}
    private record Payment(String label, String host, String spell, String own, boolean targeted) {}

    private static void finish(Game game) {
        game.getAction().checkStateEffects(true);
        while (game.getStack().addAllTriggeredAbilitiesToStack()) {
            // Announcement can add more triggered abilities.
        }
    }

    private Game fixture(String host, String own, String other) {
        Game game = initAndCreateGame();
        Player actor = game.getPlayers().get(1), opponent = game.getPlayers().get(0);
        actor.setTeam(1);
        opponent.setTeam(0);
        addCard(host, actor).setSickness(false);
        if (own.equals("Nissa, Voice of Zendikar")) {
            game.getAction().moveToPlay(addCardToZone(own, actor, ZoneType.Hand), actor, null, AbilityKey.newMap());
        } else if (!own.isEmpty()) {
            addCard(own, actor);
        }
        if (!other.isEmpty()) addCard(other, opponent);
        for (Player player : List.of(actor, opponent)) {
            player.setLife(20, null);
            for (int i = 0; i < 4; i++) addCardToZone("Island", player, ZoneType.Library);
        }
        game.getPhaseHandler().devModeSet(PhaseType.MAIN1, actor);
        finish(game);
        return game;
    }

    private static void checkpoint(Game game, String label, String stage, Card source) {
        Player actor = game.getPlayers().get(1), opponent = game.getPlayers().get(0);
        var pool = actor.getManaPool();
        int counters = actor.getCardsIn(ZoneType.Battlefield).stream()
                .filter(card -> card.getName().equals("Ajani's Pridemate")).findFirst()
                .map(card -> card.getCounters(CounterEnumType.P1P1)).orElse(0);
        System.out.printf("TRACE mana-life|%s|%s|%d|%d|%d|%b|%d/%d/%d/%d/%d/%d|%d%n", label, stage,
                game.getStack().size(), actor.getLife(), opponent.getLife(), source.isTapped(),
                pool.getAmountOfColor((byte) 1), pool.getAmountOfColor((byte) 2), pool.getAmountOfColor((byte) 4),
                pool.getAmountOfColor((byte) 8), pool.getAmountOfColor((byte) 16), pool.getAmountOfColor((byte) 32), counters);
    }

    private static Card findSource(Player actor, String name) {
        return actor.getCardsIn(ZoneType.Battlefield).stream()
                .filter(card -> card.getName().equals(name)).findFirst().orElseThrow();
    }

    private static void resolve(Game game) {
        while (!game.getStack().isEmpty()) {
            game.getStack().resolveStack();
            finish(game);
        }
    }

    private void run() {
        for (Direct test : List.of(
                new Direct("grove-colorless", "Grove of the Burnwillows", "C", "C", "", ""),
                new Direct("grove-red", "Grove of the Burnwillows", "Combo R G", "R", "", ""),
                new Direct("grove-green", "Grove of the Burnwillows", "Combo R G", "G", "", ""),
                new Direct("talisman", "Pristine Talisman", "C", "C", "Ajani's Pridemate", ""),
                new Direct("tom-alone", "Black Tom Cassidy", "G", "G", "", ""),
                new Direct("tom-mutant", "Black Tom Cassidy", "G", "G", "Universal Automaton", ""),
                new Direct("tom-opponent", "Black Tom Cassidy", "G", "G", "", "Universal Automaton"),
                new Direct("avid-none", "Avid Reclaimer", "Combo G U", "U", "", ""),
                new Direct("avid-nissa", "Avid Reclaimer", "Combo G U", "U", "Nissa, Voice of Zendikar", ""),
                new Direct("elevator", "Temur Elevator", "Combo G U R", "U", "", ""),
                new Direct("blessed", "Temur Elevator", "Combo G U R", "U", "", ""),
                new Direct("altar-alone", "Altar of the Pantheon", "Any", "U", "", ""),
                new Direct("altar-legendary", "Altar of the Pantheon", "Any", "U", "Day of Destiny", ""))) {
            Game game = fixture(test.host(), test.own(), test.other());
            Player actor = game.getPlayers().get(1);
            if (test.label().equals("blessed")) actor.setBlessing(true, "???");
            Card source = findSource(actor, test.host());
            SpellAbility mana = source.getManaAbilities().stream().filter(a -> test.output().equals(a.getParam("Produced")))
                    .findFirst().orElseThrow();
            mana.setActivatingPlayer(actor);
            mana.getManaPart().setExpressChoice(test.color());
            if (!ComputerUtil.playNoStack(actor, mana, game, false)) throw new AssertionError(test);
            finish(game);
            checkpoint(game, test.label(), "produced", source);
            resolve(game);
            checkpoint(game, test.label(), "settled", source);
        }

        for (Payment test : List.of(
                new Payment("pay-grove-red", "Grove of the Burnwillows", "Lightning Bolt", "", true),
                new Payment("pay-grove-generic", "Grove of the Burnwillows", "Sol Ring", "", false),
                new Payment("pay-talisman", "Pristine Talisman", "Sol Ring", "Ajani's Pridemate", false),
                new Payment("pay-elevator", "Temur Elevator", "Lightning Bolt", "", true))) {
            Game game = fixture(test.host(), test.own(), "");
            Player actor = game.getPlayers().get(1), opponent = game.getPlayers().get(0);
            Card source = findSource(actor, test.host());
            SpellAbility spell = addCardToZone(test.spell(), actor, ZoneType.Hand).getFirstSpellAbility();
            spell.setActivatingPlayer(actor);
            if (!((PlayerControllerAi) actor.getController()).playWithRollback(spell, action -> {
                if (test.targeted()) action.getTargets().add(opponent);
            })) throw new AssertionError(test);
            finish(game);
            checkpoint(game, test.label(), "paid", source);
            resolve(game);
            checkpoint(game, test.label(), "resolved", source);
        }
    }

    private void runPaymentOrder() {
        String host = "Pristine Talisman";
        Game game = fixture(host, "Ajani's Pridemate", "Chalice of the Void");
        Player actor = game.getPlayers().get(1), other = game.getPlayers().get(0);
        Card source = findSource(actor, host);
        findSource(other, "Chalice of the Void").setCounters(CounterEnumType.CHARGE, 1);
        finish(game);
        SpellAbility spell = addCardToZone("Sol Ring", actor, ZoneType.Hand).getFirstSpellAbility();
        spell.setActivatingPlayer(actor);
        if (!((PlayerControllerAi) actor.getController()).playWithRollback(spell, action -> {})) {
            throw new AssertionError("could not cast Sol Ring");
        }
        finish(game);
        checkpoint(game, "pay-with-chalice", "paid", source);
        game.getStack().resolveStack();
        finish(game);
        checkpoint(game, "pay-with-chalice", "countered", source);
        resolve(game);
        checkpoint(game, "pay-with-chalice", "resolved", source);
    }

    private void runDevotion() {
        Game game = fixture("Altar of the Pantheon", "", "");
        Player actor = game.getPlayers().get(1);
        Card altar = findSource(actor, "Altar of the Pantheon");
        Card heliod = addCard("Heliod, God of the Sun", actor);
        addCard("Serra Angel", actor);
        addCard("Savannah Lions", actor);
        finish(game);
        for (String stage : List.of("present", "removed")) {
            if (stage.equals("removed")) {
                game.getAction().moveToHand(altar, null);
                finish(game);
            }
            int white = AbilityUtils.calculateAmount(heliod, "Count$Devotion.White", heliod.getStaticAbilities().get(0));
            System.out.printf("TRACE mana-life|altar-devotion|%s|%d|%b%n", stage, white, heliod.isCreature());
        }
    }

    public static void main(String[] args) {
        try {
            var trace = new ManaLifeTrace();
            trace.initializeModel();
            trace.run();
            trace.runPaymentOrder();
            trace.runDevotion();
        } catch (Throwable problem) {
            problem.printStackTrace();
            System.exit(1);
        }
    }
}
