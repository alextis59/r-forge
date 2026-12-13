package forge.ai.simulation;

import forge.ai.ComputerUtil;
import forge.ai.PlayerControllerAi;
import forge.game.Game;
import forge.game.ability.ApiType;
import forge.game.card.Card;
import forge.game.phase.PhaseType;
import forge.game.player.Player;
import forge.game.spellability.SpellAbility;
import forge.game.trigger.WrappedAbility;
import forge.game.zone.ZoneType;
import java.util.List;

public final class LifeRecoveryTrace extends SimulationTest {
    private static final String GROVE = "Grove of the Burnwillows";
    private static final String FIRE = "Punishing Fire";
    private static final String KNIGHT = "Deathless Knight";

    private record Board(Game game, Player actor, Player other) {}

    private Board fixture(String... lands) {
        Game game = initAndCreateGame();
        Player actor = game.getPlayers().get(1);
        Player other = game.getPlayers().get(0);
        for (String land : lands) {
            addCard(land, actor);
        }
        for (Player player : List.of(actor, other)) {
            player.setLife(20, null);
            for (int i = 0; i < 4; i++) {
                addCardToZone("Island", player, ZoneType.Library);
            }
        }
        game.getPhaseHandler().devModeSet(PhaseType.MAIN1, actor);
        finish(game);
        return new Board(game, actor, other);
    }

    private static void finish(Game game) {
        game.getAction().checkStateEffects(true);
        while (game.getStack().addAllTriggeredAbilitiesToStack()) {
            // Announcement can add more triggered abilities.
        }
    }

    private static void resolve(Board board) {
        if (board.game().getStack().isEmpty()) {
            throw new AssertionError("expected an ability or spell");
        }
        board.game().getStack().resolveStack();
        finish(board.game());
    }

    private static void choosePayment(Board board, boolean accept) {
        Player actor = board.actor();
        actor.dangerouslySetController(new PlayerControllerAi(board.game(), actor, actor.getLobbyPlayer()) {
            @Override
            public boolean confirmTrigger(WrappedAbility ability) {
                return ability.getHostCard().getName().equals(FIRE) ? accept : super.confirmTrigger(ability);
            }
        });
    }

    private static long count(Player actor, ZoneType zone, String name) {
        return actor.getCardsIn(zone).stream().filter(card -> card.getName().equals(name)).count();
    }

    private static void checkpoint(Board board, String label, String stage, String name) {
        Player actor = board.actor();
        System.out.printf("TRACE life-recovery|%s|%s|%d|%d|%d|%d|%d|%d|%d%n",
                label, stage, board.game().getStack().size(), actor.getLife(), board.other().getLife(),
                actor.getManaPool().getAmountOfColor((byte) 8), count(actor, ZoneType.Hand, name),
                count(actor, ZoneType.Graveyard, name), count(actor, ZoneType.Exile, name));
    }

    private static void mana(Board board, Card source, String output, String color) {
        SpellAbility ability = source.getManaAbilities().stream()
                .filter(candidate -> output.equals(candidate.getParam("Produced"))).findFirst().orElseThrow();
        ability.setActivatingPlayer(board.actor());
        ability.getManaPart().setExpressChoice(color);
        if (!ComputerUtil.playNoStack(board.actor(), ability, board.game(), false)) {
            throw new AssertionError("could not activate " + source.getName());
        }
        finish(board.game());
    }

    private static void cast(Board board, Card card, boolean targeted) {
        play(board, card.getFirstSpellAbility(), targeted);
    }

    private static void play(Board board, SpellAbility spell, boolean targeted) {
        spell.setActivatingPlayer(board.actor());
        if (!((PlayerControllerAi) board.actor().getController()).playWithRollback(spell, action -> {
            if (targeted) action.getTargets().add(board.other());
        })) {
            throw new AssertionError("could not play " + spell);
        }
        finish(board.game());
    }

    private static void gain(Player player, int amount) {
        player.gainLife(amount, null, null);
        finish(player.getGame());
    }

    private void run() {
        for (String label : List.of("colorless", "red-accept", "red-decline")) {
            Board board = fixture(GROVE);
            boolean colored = !label.equals("colorless");
            addCardToZone(FIRE, board.actor(), ZoneType.Graveyard);
            finish(board.game());
            choosePayment(board, label.equals("red-accept"));
            Card grove = board.actor().getCardsIn(ZoneType.Battlefield).get(0);
            mana(board, grove, colored ? "Combo R G" : "C", colored ? "R" : "C");
            checkpoint(board, label, "produced", FIRE);
            if (colored) resolve(board);
            checkpoint(board, label, "settled", FIRE);
        }

        Board fresh = fixture(GROVE);
        addCardToZone(FIRE, fresh.actor(), ZoneType.Graveyard);
        finish(fresh.game());
        choosePayment(fresh, true);
        gain(fresh.other(), 1);
        checkpoint(fresh, "fresh", "triggered", FIRE);
        resolve(fresh);
        checkpoint(fresh, "fresh", "paid", FIRE);
        choosePayment(fresh, false);
        if (!fresh.game().getStack().isEmpty()) resolve(fresh);
        checkpoint(fresh, "fresh", "settled", FIRE);

        Board spell = fixture(GROVE);
        addCardToZone(FIRE, spell.actor(), ZoneType.Graveyard);
        choosePayment(spell, false);
        cast(spell, addCardToZone("Lightning Bolt", spell.actor(), ZoneType.Hand), true);
        checkpoint(spell, "other-spell", "cast", FIRE);
        resolve(spell);
        checkpoint(spell, "other-spell", "declined", FIRE);
        resolve(spell);
        checkpoint(spell, "other-spell", "resolved", FIRE);

        Board reentry = fixture("Mountain", "Wild Mongrel");
        Card oldFire = addCardToZone(FIRE, reentry.actor(), ZoneType.Graveyard);
        finish(reentry.game());
        choosePayment(reentry, true);
        gain(reentry.other(), 1);
        reentry.game().getAction().moveToHand(oldFire, null);
        finish(reentry.game());
        Card mongrel = reentry.actor().getCardsIn(ZoneType.Battlefield).get(1);
        SpellAbility pump = mongrel.getSpellAbilities().stream()
                .filter(ability -> ability.getApi() == ApiType.Pump).findFirst().orElseThrow();
        play(reentry, pump, false);
        resolve(reentry);
        checkpoint(reentry, "new-visit", "reentered", FIRE);
        resolve(reentry);
        if (!reentry.actor().getCardsIn(ZoneType.Battlefield).get(0).isTapped()
                || reentry.actor().getCardsIn(ZoneType.Graveyard).stream()
                .noneMatch(card -> card.getId() == oldFire.getId())) {
            throw new AssertionError("the old trigger should pay without returning the reentered card");
        }
        checkpoint(reentry, "new-visit", "settled", FIRE);

        Board frozen = fixture(GROVE);
        addCardToZone(FIRE, frozen.actor(), ZoneType.Graveyard);
        addCard("Platinum Emperion", frozen.other());
        finish(frozen.game());
        mana(frozen, frozen.actor().getCardsIn(ZoneType.Battlefield).get(0), "Combo R G", "R");
        checkpoint(frozen, "frozen", "produced", FIRE);

        Board will = fixture("Swamp", "Swamp", "Swamp", GROVE, "Wastes");
        Card fire = addCardToZone(FIRE, will.actor(), ZoneType.Graveyard);
        for (Card land : will.actor().getCardsIn(ZoneType.Battlefield)) {
            if (land.getName().equals("Swamp")) mana(will, land, "B", "B");
        }
        cast(will, addCardToZone("Yawgmoth's Will", will.actor(), ZoneType.Hand), false);
        resolve(will);
        cast(will, fire, true);
        checkpoint(will, "self-cast", "cast", FIRE);
        resolve(will);
        checkpoint(will, "self-cast", "resolved", FIRE);

        Board knight = fixture();
        gain(knight.actor(), 1);
        addCardToZone(KNIGHT, knight.actor(), ZoneType.Graveyard);
        finish(knight.game());
        gain(knight.other(), 1);
        gain(knight.actor(), 1);
        checkpoint(knight, "knight", "later-gain", KNIGHT);
        for (Player player : knight.game().getPlayers()) {
            player.onCleanupPhase();
        }
        knight.game().getPhaseHandler().devModeSet(PhaseType.UNTAP, knight.other());
        gain(knight.actor(), 0);
        checkpoint(knight, "knight", "nothing-gained", KNIGHT);
        gain(knight.actor(), 2);
        gain(knight.actor(), 1);
        checkpoint(knight, "knight", "new-turn", KNIGHT);
        resolve(knight);
        checkpoint(knight, "knight", "settled", KNIGHT);
    }

    public static void main(String[] args) {
        try {
            var trace = new LifeRecoveryTrace();
            trace.initializeModel();
            trace.run();
        } catch (Throwable problem) {
            problem.printStackTrace();
            System.exit(1);
        }
    }
}
