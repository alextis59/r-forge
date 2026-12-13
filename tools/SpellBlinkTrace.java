package forge.ai.simulation;

import forge.ai.PlayerControllerAi;
import forge.game.Game;
import forge.game.ability.AbilityKey;
import forge.game.card.Card;
import forge.game.card.CounterEnumType;
import forge.game.keyword.Keyword;
import forge.game.phase.PhaseType;
import forge.game.player.Player;
import forge.game.zone.ZoneType;
import java.util.List;

public final class SpellBlinkTrace extends SimulationTest {
    private Game fixture(String[] own, String[] opponents) {
        Game game = initAndCreateGame();
        Player player = game.getPlayers().get(1), other = game.getPlayers().get(0);
        player.setTeam(1);
        other.setTeam(0);
        for (Player p : List.of(player, other)) {
            p.setLife(20, null);
            addCards("Island", 6, p);
            addCards("Plains", 5, p);
            addCardToZone("Mountain", p, ZoneType.Library);
            addCardToZone("Forest", p, ZoneType.Library);
        }
        for (String name : own) addCard(name, player);
        for (String name : opponents) addCard(name, other);
        game.getPhaseHandler().devModeSet(PhaseType.MAIN1, player);
        finish(game);
        return game;
    }

    private static Card find(Player player, String name) {
        return player.getCardsIn(ZoneType.Battlefield).stream()
                .filter(card -> card.getName().equals(name)).findFirst().orElseThrow();
    }

    private static String board(Player player) {
        List<String> cards = player.getCardsIn(ZoneType.Battlefield).stream()
                .filter(card -> !List.of("Plains", "Island").contains(card.getName()))
                .map(card -> card.getName() + ":" + card.isTapped() + ":"
                        + card.getCounters(CounterEnumType.P1P1) + ":" + card.hasKeyword(Keyword.FIRST_STRIKE))
                .sorted().toList();
        return player.getLife() + ":" + player.getCardsIn(ZoneType.Hand).size() + ":" + String.join(",", cards);
    }

    private static void trace(Game game, String scenario, String step) {
        System.out.printf("TRACE spell-blink|%s|%s|%d|%s|%s%n", scenario, step, game.getStack().size(),
                board(game.getPlayers().get(1)), board(game.getPlayers().get(0)));
    }

    private void cast(Player player, String name, Card... targets) {
        Card card = addCardToZone(name, player, ZoneType.Hand);
        var spell = card.getFirstSpellAbility();
        spell.setActivatingPlayer(player);
        if (!((PlayerControllerAi) player.getController()).playWithRollback(spell, ability -> {
                for (Card target : targets) {
                    if (!ability.canTarget(target)) throw new AssertionError("Illegal target " + target);
                    ability.getTargets().add(target);
                }
            })) {
            throw new AssertionError("Could not cast " + name);
        }
    }

    private static void finish(Game game) {
        game.getAction().checkStateEffects(true);
        while (game.getStack().addAllTriggeredAbilitiesToStack()) {
            // Targets can create ward triggers during announcement.
        }
    }

    private static void resolveOne(Game game) {
        game.getStack().resolveStack();
        finish(game);
    }

    private static void resolve(Game game) {
        while (!game.getStack().isEmpty()) resolveOne(game);
    }

    private void controllers() {
        for (String name : List.of("Cloudshift", "Flicker of Fate")) {
            Game game = fixture(new String[]{}, new String[]{"Grizzly Bears"});
            Player p = game.getPlayers().get(1), q = game.getPlayers().get(0);
            Card target = find(q, "Grizzly Bears");
            target.addTempController(p, game.getNextTimestamp());
            game.getAction().controllerChangeZoneCorrection(target);
            target.addCounterInternal(CounterEnumType.P1P1, 2, p, false, null, null);
            target.setTapped(true);
            long timestamp = target.getGameTimestamp();
            cast(p, name, target);
            trace(game, name, "announced");
            resolve(game);
            Card returned = find(name.equals("Cloudshift") ? p : q, target.getName());
            if (returned.getId() != target.getId() || returned.getOwner() != q
                    || returned.getGameTimestamp() == timestamp) throw new AssertionError(name);
            trace(game, name, "resolved");
        }
    }

    private void group() {
        for (String scenario : List.of("all", "partial", "none", "new-visit")) {
            Game game = fixture(new String[]{"Soul Warden", "Elvish Visionary"}, new String[]{});
            Player p = game.getPlayers().get(1);
            Card warden = find(p, "Soul Warden"), visionary = find(p, "Elvish Visionary");
            cast(p, "Ghostly Flicker", warden, visionary);
            trace(game, scenario, "announced");
            if (scenario.equals("none")) game.getAction().moveToHand(warden, null);
            if (!scenario.equals("all")) {
                Card inHand = game.getAction().moveToHand(visionary, null);
                if (scenario.equals("new-visit")) {
                    game.getAction().moveToPlay(inHand, p, null, AbilityKey.newMap());
                    finish(game);
                    while (game.getStack().size() > 1) resolveOne(game);
                }
            }
            resolveOne(game);
            trace(game, scenario, "returned");
            resolve(game);
            trace(game, scenario, "done");
        }
    }

    private void draw() {
        for (String scenario : List.of("zero-draw", "invalid-draw", "valid-draw")) {
            Game game = fixture(new String[]{"Grizzly Bears"}, new String[]{});
            Player p = game.getPlayers().get(1);
            Card bear = find(p, "Grizzly Bears");
            if (scenario.equals("zero-draw")) cast(p, "Scrollshift");
            else cast(p, "Scrollshift", bear);
            if (scenario.equals("invalid-draw")) game.getAction().moveToGraveyard(bear, null);
            resolve(game);
            trace(game, scenario, "done");
        }
        for (String name : List.of("Storm Crow", "Grizzly Bears")) {
            Game game = fixture(new String[]{name}, new String[]{});
            Player p = game.getPlayers().get(1);
            cast(p, "Splash Portal", find(p, name));
            resolve(game);
            trace(game, "portal-" + name, "done");
        }
    }

    private void counters() {
        for (String[] row : new String[][]{
            {"Planar Incision", "Grizzly Bears", "One"},
            {"Planar Incision", "Ornithopter", "One"},
            {"Planar Incision", "Darksteel Ingot", "One"},
            {"Essence Flux", "Lantern Kami", "One"},
            {"Essence Flux", "Grizzly Bears", "One"},
            {"Hallowed Respite", "Grizzly Bears", "One"},
            {"Hallowed Respite", "Grizzly Bears", "Two"},
            {"Justiciar's Portal", "Grizzly Bears", "One"},
        }) {
            boolean own = row[2].equals("One");
            Game game = own ? fixture(new String[]{"Conclave Mentor", row[1]}, new String[]{})
                    : fixture(new String[]{"Conclave Mentor"}, new String[]{row[1]});
            Player p = game.getPlayers().get(1);
            Card target = find(own ? p : game.getPlayers().get(0), row[1]);
            cast(p, row[0], target);
            resolve(game);
            trace(game, String.join("-", row), "done");
        }
    }

    public static void main(String[] args) {
        try {
            var trace = new SpellBlinkTrace();
            trace.initializeModel();
            trace.controllers();
            trace.group();
            trace.draw();
            trace.counters();
        } catch (Throwable error) {
            error.printStackTrace();
            System.exit(1);
        }
        System.exit(0);
    }
}
