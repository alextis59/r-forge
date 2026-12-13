package forge.ai.simulation;

import forge.ai.PlayerControllerAi;
import forge.game.Game;
import forge.game.GameObject;
import forge.game.card.Card;
import forge.game.phase.PhaseType;
import forge.game.player.Player;
import forge.game.spellability.SpellAbility;
import forge.game.zone.ZoneType;

public final class DiscardCountTrace extends SimulationTest {
    private Game fixture(String land, int count) {
        Game game = initAndCreateGame();
        Player one = game.getPlayers().getFirst(), two = game.getPlayers().getLast();
        one.setTeam(0);
        two.setTeam(1);
        game.getPhaseHandler().devModeSet(PhaseType.MAIN1, one);
        addCards(land, count, one);
        for (Player player : game.getPlayers()) {
            for (int i = 0; i < 10; i++) addCardToZone("Island", player, ZoneType.Library);
        }
        return game;
    }

    private static void finish(Game game) {
        game.getAction().checkStateEffects(true);
        while (game.getStack().addAllTriggeredAbilitiesToStack()) { }
    }

    private static void drain(Game game) {
        while (!game.getStack().isEmpty()) {
            game.getStack().resolveStack();
            finish(game);
        }
    }

    private static boolean announce(Player player, SpellAbility ability, GameObject target) {
        ability.setActivatingPlayer(player);
        finish(player.getGame());
        boolean paid = ((PlayerControllerAi) player.getController()).playWithRollback(ability, cast -> {
            cast.resetTargets();
            if (target != null) cast.getTargets().add(target);
        });
        finish(player.getGame());
        return paid;
    }

    private void cast(Player player, String name, GameObject target) {
        Card card = addCardToZone(name, player, ZoneType.Hand);
        if (!announce(player, card.getFirstSpellAbility(), target)) {
            throw new AssertionError("Could not cast " + name);
        }
    }

    private void startCycling(Player player, String name) {
        Card cycler = addCardToZone(name, player, ZoneType.Hand);
        SpellAbility ability = cycler.getSpellAbilities().stream().filter(SpellAbility::isCycling)
                .findFirst().orElseThrow();
        if (!announce(player, ability, null)) throw new AssertionError("Could not cycle " + name);
    }

    private static long tapped(Player player) {
        return player.getCardsIn(ZoneType.Battlefield).stream().filter(Card::isTapped).count();
    }

    private static int hand(Player player) {
        return player.getCardsIn(ZoneType.Hand).size();
    }

    private void price(String name, boolean otherPlayer, int cycled) {
        Game game = fixture("Swamp", 5);
        Player one = game.getPlayers().getFirst(), two = game.getPlayers().getLast();
        for (int i = 0; i < cycled; i++) {
            startCycling(otherPlayer ? two : one, "Street Wraith");
            drain(game);
        }
        addCardToZone("Forest", one, ZoneType.Graveyard);
        cast(one, "Hollow One", null);
        drain(game);
        System.out.printf("TRACE discard-count|hollow-%s|%d%n", name, tapped(one));
    }

    private void beforeCyclingResolves() {
        Game game = fixture("Swamp", 5);
        Player one = game.getPlayers().getFirst();
        addCard("Vedalken Orrery", one);
        startCycling(one, "Hollow One");
        long cycle = tapped(one);
        cast(one, "Hollow One", null);
        drain(game);
        System.out.printf("TRACE discard-count|hollow-cycle-cost|%d|%d%n", cycle, tapped(one) - cycle);
    }

    private void reset() {
        Game game = fixture("Swamp", 3);
        Player one = game.getPlayers().getFirst();
        startCycling(one, "Street Wraith");
        drain(game);
        Card hollow = addCardToZone("Hollow One", one, ZoneType.Hand);
        game.onCleanupPhase();
        boolean paid = announce(one, hollow.getFirstSpellAbility(), null);
        System.out.printf("TRACE discard-count|reset|%b%n", paid);
    }

    private void fortune() {
        Game game = fixture("Mountain", 4);
        Player one = game.getPlayers().getFirst(), two = game.getPlayers().getLast();
        startCycling(one, "Street Wraith");
        drain(game);
        addCardToZone("Forest", one, ZoneType.Hand);
        addCardToZone("Swamp", two, ZoneType.Hand);
        cast(one, "Change of Fortune", null);
        drain(game);
        System.out.printf("TRACE discard-count|fortune|%d|%d|%d%n", hand(one),
                one.getCardsIn(ZoneType.Graveyard).size(), hand(two));
    }

    private void salvage() {
        Game game = fixture("Swamp", 1);
        Player one = game.getPlayers().getFirst(), two = game.getPlayers().getLast();
        cast(one, "Dream Salvage", two);
        startCycling(two, "Street Wraith");
        drain(game);
        System.out.printf("TRACE discard-count|salvage|%d|%d%n", hand(one), hand(two));
    }

    private void recalibrate(boolean discarded) {
        Game game = fixture("Island", 2);
        Player one = game.getPlayers().getFirst(), two = game.getPlayers().getLast();
        if (discarded) {
            startCycling(one, "Street Wraith");
            drain(game);
        }
        Card bear = addCard("Grizzly Bears", two);
        cast(one, "Recalibrate", bear);
        drain(game);
        System.out.printf("TRACE discard-count|recalibrate-%b|%d|%d%n", discarded, hand(one), hand(two));
    }

    public static void main(String[] args) {
        try {
            DiscardCountTrace trace = new DiscardCountTrace();
            trace.initializeModel();
            trace.price("none", false, 0);
            trace.price("cycled", false, 1);
            trace.price("other-player", true, 1);
            trace.price("zero", false, 3);
            trace.beforeCyclingResolves();
            trace.reset();
            trace.fortune();
            trace.salvage();
            trace.recalibrate(false);
            trace.recalibrate(true);
            System.exit(0);
        } catch (Throwable error) {
            error.printStackTrace();
            System.exit(1);
        }
    }
}
