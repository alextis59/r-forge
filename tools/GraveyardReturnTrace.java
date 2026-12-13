package forge.ai.simulation;

import forge.ai.PlayerControllerAi;
import forge.game.Game;
import forge.game.ability.AbilityKey;
import forge.game.card.Card;
import forge.game.phase.PhaseType;
import forge.game.player.Player;
import forge.game.spellability.AbilitySub;
import forge.game.spellability.SpellAbility;
import forge.game.zone.ZoneType;
import java.util.ArrayList;
import java.util.Arrays;
import java.util.List;
import java.util.stream.Collectors;

public final class GraveyardReturnTrace extends SimulationTest {
    private static final String LOAM = "Life from the Loam";

    private Game fixture(String land, int count) {
        Game game = initAndCreateGame();
        Player one = game.getPlayers().getFirst(), two = game.getPlayers().getLast();
        one.setTeam(0);
        two.setTeam(1);
        game.getPhaseHandler().devModeSet(PhaseType.MAIN1, one);
        addCards(land, count, one);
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

    private SpellAbility hand(Player player, String name) {
        return addCardToZone(name, player, ZoneType.Hand).getFirstSpellAbility();
    }

    private static void announce(Player player, SpellAbility spell, Card... targets) {
        spell.setActivatingPlayer(player);
        finish(player.getGame());
        if (!((PlayerControllerAi) player.getController()).playWithRollback(spell, cast -> {
            cast.resetTargets();
            for (Card target : targets) cast.getTargets().add(target);
        })) throw new AssertionError("Could not cast " + spell);
        finish(player.getGame());
    }

    private static String handNames(Player player) {
        return player.getCardsIn(ZoneType.Hand).stream().map(Card::getName).sorted()
                .collect(Collectors.joining(","));
    }

    private void loam(int count) {
        Game game = fixture("Forest", 2);
        Player one = game.getPlayers().getFirst(), two = game.getPlayers().getLast();
        Card[] lands = {
            addCardToZone("Forest", one, ZoneType.Graveyard),
            addCardToZone("Forest", one, ZoneType.Graveyard),
            addCardToZone("Wasteland", one, ZoneType.Graveyard),
            addCardToZone("Thespian's Stage", one, ZoneType.Graveyard)
        };
        addCardToZone("Grizzly Bears", one, ZoneType.Graveyard);
        addCardToZone("Forest", two, ZoneType.Graveyard);
        announce(one, hand(one, LOAM), Arrays.copyOf(lands, count));
        drain(game);
        System.out.printf("TRACE graveyard-return|loam-%d|%s|%d%n",
                count, handNames(one), one.getCardsIn(ZoneType.Graveyard).size());
    }

    private void revisited() {
        Game game = fixture("Forest", 2);
        Player one = game.getPlayers().getFirst();
        Card waste = addCardToZone("Wasteland", one, ZoneType.Graveyard);
        Card forest = addCardToZone("Forest", one, ZoneType.Graveyard);
        SpellAbility spell = hand(one, LOAM);
        announce(one, spell, waste, forest);
        game.getAction().moveToLibrary(waste, 0, null);
        one.mill(1, ZoneType.Graveyard, spell, AbilityKey.newMap());
        finish(game);
        drain(game);
        boolean atRest = one.getCardsIn(ZoneType.Graveyard).stream()
                .anyMatch(card -> card.getName().equals("Wasteland"));
        System.out.printf("TRACE graveyard-return|revisited|%s|%b%n", handNames(one), atRest);
    }

    private void dredge(int size) {
        Game game = fixture("Forest", 2);
        Player one = game.getPlayers().getFirst();
        addCardToZone(LOAM, one, ZoneType.Graveyard);
        for (int i = 0; i < size - 3; i++) addCardToZone("Island", one, ZoneType.Library);
        for (String name : List.of("Grizzly Bears", "Forest", "Wasteland")) {
            Card top = addCardToZone(name, one, ZoneType.Library);
            game.getAction().moveToLibrary(top, 0, null);
        }
        finish(game);
        one.drawCards(1);
        finish(game);
        int remaining = one.getCardsIn(ZoneType.Library).size();
        String afterDraw = handNames(one);
        if (one.getCardsIn(ZoneType.Hand).getFirst().getName().equals(LOAM)) {
            Card[] lands = one.getCardsIn(ZoneType.Graveyard).stream().filter(Card::isLand).toArray(Card[]::new);
            announce(one, one.getCardsIn(ZoneType.Hand).getFirst().getFirstSpellAbility(), lands);
            drain(game);
        }
        System.out.printf("TRACE graveyard-return|dredge-%d|%s|%d|%s%n",
                size, afterDraw, remaining, handNames(one));
    }

    private void uprising(String name, int count, int removed) {
        Game game = fixture("Swamp", 5);
        Player one = game.getPlayers().getFirst();
        Card[] cards = {
            addCardToZone("Grizzly Bears", one, ZoneType.Graveyard),
            addCardToZone("Hill Giant", one, ZoneType.Graveyard)
        };
        addCardToZone("Island", one, ZoneType.Library);
        announce(one, hand(one, "Urborg Uprising"), Arrays.copyOf(cards, count));
        for (int i = 0; i < removed; i++) game.getAction().exile(cards[i], null, null);
        finish(game);
        drain(game);
        System.out.printf("TRACE graveyard-return|uprising-%s|%s%n", name, handNames(one));
    }

    private void chant() {
        Game game = fixture("Swamp", 1);
        Player one = game.getPlayers().getFirst();
        addCardToZone("Grizzly Bears", one, ZoneType.Graveyard);
        Card corpse = addCardToZone("Walking Corpse", one, ZoneType.Graveyard);
        Card zombies = addCardToZone("Scathe Zombies", one, ZoneType.Graveyard);
        SpellAbility spell = hand(one, "Ghoulcaller's Chant");
        PlayerControllerAi selector = new PlayerControllerAi(game, one, one.getLobbyPlayer()) {
            @Override
            public List<AbilitySub> chooseModeForAbility(SpellAbility spell, List<AbilitySub> options,
                    int minimum, int maximum, boolean repeat) {
                AbilitySub two = options.get(1);
                two.setActivatingPlayer(one);
                two.resetTargets();
                two.getTargets().add(corpse);
                two.getTargets().add(zombies);
                return new ArrayList<>(List.of(two));
            }
        };
        one.runWithController(() -> announce(one, spell), selector);
        drain(game);
        System.out.printf("TRACE graveyard-return|chant|%s%n", handNames(one));
    }

    public static void main(String[] args) {
        try {
            GraveyardReturnTrace trace = new GraveyardReturnTrace();
            trace.initializeModel();
            for (int i = 0; i <= 3; i++) trace.loam(i);
            trace.revisited();
            trace.dredge(8);
            trace.dredge(9);
            trace.uprising("empty", 0, 0);
            trace.uprising("partial", 2, 1);
            trace.uprising("gone", 2, 2);
            trace.chant();
            System.exit(0);
        } catch (Throwable error) {
            error.printStackTrace();
            System.exit(1);
        }
    }
}
