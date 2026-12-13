package forge.ai.simulation;

import forge.ai.PlayerControllerAi;
import forge.game.Game;
import forge.game.ability.AbilityKey;
import forge.game.card.Card;
import forge.game.phase.PhaseType;
import forge.game.player.Player;
import forge.game.spellability.SpellAbility;
import forge.game.trigger.TriggerType;
import forge.game.trigger.WrappedAbility;
import forge.game.zone.ZoneType;

public final class GraveyardRecurrenceTrace extends SimulationTest {
    private static final String ICHORID = "Ichorid";
    private static final String AMALGAM = "Prized Amalgam";

    private Game fixture() {
        Game game = initAndCreateGame();
        Player one = game.getPlayers().getFirst(), two = game.getPlayers().getLast();
        one.setTeam(0);
        two.setTeam(1);
        game.getPhaseHandler().devModeSet(PhaseType.MAIN1, one);
        for (Player p : game.getPlayers()) {
            for (int i = 0; i < 10; i++) addCardToZone("Island", p, ZoneType.Library);
        }
        return game;
    }

    private static void finish(Game game) {
        game.getAction().checkStateEffects(true);
        while (game.getStack().addAllTriggeredAbilitiesToStack()) { }
    }

    private static void drain(Game game) {
        finish(game);
        while (!game.getStack().isEmpty()) {
            game.getStack().resolveStack();
            finish(game);
        }
    }

    private static void phase(Player player, PhaseType phase) {
        Game game = player.getGame();
        game.getPhaseHandler().devModeSet(phase, player);
        finish(game);
        game.getTriggerHandler().runTrigger(TriggerType.Phase, AbilityKey.mapFromPlayer(player), false);
        drain(game);
    }

    private static void cast(Player player, Card card, Card target) {
        SpellAbility spell = card.getFirstSpellAbility();
        spell.setActivatingPlayer(player);
        finish(player.getGame());
        if (!((PlayerControllerAi) player.getController()).playWithRollback(spell, announced -> {
            announced.resetTargets();
            if (target != null) announced.getTargets().add(target);
        })) throw new AssertionError("Could not cast " + card.getName());
        drain(player.getGame());
    }

    private static boolean present(Player player, ZoneType zone, String name) {
        return player.getCardsIn(zone).stream().anyMatch(card -> card.getName().equals(name));
    }

    private static boolean tapped(Player player, String name) {
        return player.getCardsIn(ZoneType.Battlefield).stream()
                .anyMatch(card -> card.getName().equals(name) && card.isTapped());
    }

    private void ichorid(boolean ownTurn) {
        Game game = fixture();
        Player one = game.getPlayers().getFirst(), two = game.getPlayers().getLast();
        for (String name : new String[]{ICHORID, "Stinkweed Imp", "Grizzly Bears", "Dark Ritual"}) {
            addCardToZone(name, one, ZoneType.Graveyard);
        }
        phase(one, PhaseType.UPKEEP);
        boolean entered = present(one, ZoneType.Battlefield, ICHORID);
        boolean paid = present(one, ZoneType.Exile, "Stinkweed Imp");
        if (!paid) throw new AssertionError("The upkeep payment did not exile Stinkweed Imp");
        phase(ownTurn ? one : two, PhaseType.END_OF_TURN);
        System.out.printf("TRACE graveyard-recurrence|ichorid-%b|%b|%b%n", ownTurn,
                entered, present(one, ZoneType.Graveyard, ICHORID));
    }

    private void decline() {
        Game game = fixture();
        Player one = game.getPlayers().getFirst();
        addCardToZone(ICHORID, one, ZoneType.Graveyard);
        addCardToZone("Stinkweed Imp", one, ZoneType.Graveyard);
        var controller = new PlayerControllerAi(game, one, one.getLobbyPlayer()) {
            @Override
            public boolean confirmTrigger(WrappedAbility trigger) {
                return false;
            }
        };
        one.runWithController(() -> phase(one, PhaseType.UPKEEP), controller);
        System.out.printf("TRACE graveyard-recurrence|ichorid-declined|%b|%d%n",
                present(one, ZoneType.Battlefield, ICHORID), one.getCardsIn(ZoneType.Exile).size());
    }

    private void pair() {
        Game game = fixture();
        Player one = game.getPlayers().getFirst();
        for (String name : new String[]{ICHORID, "Walking Corpse", AMALGAM}) {
            addCardToZone(name, one, ZoneType.Graveyard);
        }
        phase(one, PhaseType.UPKEEP);
        if (!present(one, ZoneType.Battlefield, ICHORID) || present(one, ZoneType.Battlefield, AMALGAM)) {
            throw new AssertionError("Only Ichorid should return during upkeep");
        }
        phase(one, PhaseType.END_OF_TURN);
        System.out.printf("TRACE graveyard-recurrence|dredge-pair|%b|%b%n",
                tapped(one, AMALGAM), present(one, ZoneType.Battlefield, ICHORID));
    }

    private void reanimation(boolean revisit) {
        Game game = fixture();
        Player one = game.getPlayers().getFirst(), two = game.getPlayers().getLast();
        Player owner = revisit ? one : two;
        Card amalgam = addCardToZone(AMALGAM, owner, ZoneType.Graveyard);
        Card bear = addCardToZone("Grizzly Bears", owner, ZoneType.Graveyard);
        addCard("Swamp", one);
        Card spell = addCardToZone("Reanimate", one, ZoneType.Hand);
        cast(one, spell, bear);
        if (revisit) {
            game.getAction().moveToLibrary(amalgam, 0, null);
            one.mill(1, ZoneType.Graveyard, spell.getFirstSpellAbility(), AbilityKey.newMap());
            finish(game);
        }
        phase(one, PhaseType.END_OF_TURN);
        if (revisit) {
            System.out.printf("TRACE graveyard-recurrence|amalgam-new-visit|%b%n",
                    present(one, ZoneType.Battlefield, AMALGAM));
        } else {
            System.out.printf("TRACE graveyard-recurrence|opponents-reanimation|%b%n", tapped(two, AMALGAM));
        }
    }

    private void crawler(boolean fromGraveyard) {
        Game game = fixture();
        Player one = game.getPlayers().getFirst();
        addCard("Swamp", one);
        addCard("Diregraf Ghoul", one);
        addCardToZone(AMALGAM, one, ZoneType.Graveyard);
        cast(one, addCardToZone("Gravecrawler", one, fromGraveyard ? ZoneType.Graveyard : ZoneType.Hand), null);
        phase(one, PhaseType.END_OF_TURN);
        System.out.printf("TRACE graveyard-recurrence|%s-cast|%b%n", fromGraveyard ? "graveyard" : "hand",
                tapped(one, AMALGAM));
    }

    private void afterEndStarted() {
        Game game = fixture();
        Player one = game.getPlayers().getFirst(), two = game.getPlayers().getLast();
        addCardToZone(AMALGAM, one, ZoneType.Graveyard);
        Card narcomoeba = addCardToZone("Narcomoeba", one, ZoneType.Library);
        game.getAction().moveToLibrary(narcomoeba, 0, null);
        phase(one, PhaseType.END_OF_TURN);
        SpellAbility mill = addCardToZone("Thought Scour", one, ZoneType.Hand).getFirstSpellAbility();
        mill.setActivatingPlayer(one);
        one.mill(1, ZoneType.Graveyard, mill, AbilityKey.newMap());
        drain(game);
        if (!present(one, ZoneType.Battlefield, "Narcomoeba") || present(one, ZoneType.Battlefield, AMALGAM)) {
            throw new AssertionError("Only Narcomoeba should return before the next end step");
        }
        phase(two, PhaseType.END_OF_TURN);
        System.out.printf("TRACE graveyard-recurrence|after-end-started|%b%n", tapped(one, AMALGAM));
    }

    public static void main(String[] args) {
        try {
            GraveyardRecurrenceTrace trace = new GraveyardRecurrenceTrace();
            trace.initializeModel();
            trace.ichorid(true);
            trace.ichorid(false);
            trace.decline();
            trace.pair();
            trace.reanimation(false);
            trace.reanimation(true);
            trace.crawler(true);
            trace.crawler(false);
            trace.afterEndStarted();
            System.exit(0);
        } catch (Throwable error) {
            error.printStackTrace();
            System.exit(1);
        }
    }
}
