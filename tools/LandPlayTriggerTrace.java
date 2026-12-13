package forge.ai.simulation;

import forge.ai.PlayerControllerAi;
import forge.game.Game;
import forge.game.ability.AbilityKey;
import forge.game.card.Card;
import forge.game.card.CounterEnumType;
import forge.game.phase.PhaseType;
import forge.game.player.Player;
import forge.game.trigger.WrappedAbility;
import forge.game.zone.ZoneType;
import java.util.List;

public final class LandPlayTriggerTrace extends SimulationTest {
    private record Case(String label, String host, boolean ownHost, boolean play) {}

    private static void finish(Game game) {
        game.getAction().checkStateEffects(true);
        while (game.getStack().addAllTriggeredAbilitiesToStack()) {
            // Announcement can add more triggered abilities.
        }
    }

    private Game fixture() {
        Game game = initAndCreateGame();
        Player actor = game.getPlayers().get(1), other = game.getPlayers().get(0);
        actor.setTeam(1);
        other.setTeam(0);
        for (Player player : List.of(actor, other)) {
            player.setLife(20, null);
            for (int i = 0; i < 4; i++) addCardToZone("Island", player, ZoneType.Library);
        }
        game.getPhaseHandler().devModeSet(PhaseType.MAIN1, actor);
        return game;
    }

    private static void resolve(Game game) {
        while (!game.getStack().isEmpty()) {
            game.getStack().resolveStack();
            finish(game);
        }
    }

    private static Card find(Player holder, String name) {
        return holder.getCardsIn(ZoneType.Battlefield).stream()
                .filter(card -> card.getName().equals(name)).findFirst().orElse(null);
    }

    private static void checkpoint(Game game, Case scenario, String stage, Player actor, Player other) {
        Player holder = scenario.ownHost() ? actor : other;
        Card host = find(holder, scenario.host());
        long graveyard = holder.getCardsIn(ZoneType.Graveyard).stream()
                .filter(card -> card.getName().equals(scenario.host())).count();
        System.out.printf("TRACE played-land|%s|%s|%d|%d|%d|%d|%d|%d%n", scenario.label(), stage,
                game.getStack().size(), actor.getCardsIn(ZoneType.Hand).size(), other.getCardsIn(ZoneType.Hand).size(),
                host == null ? 0 : 1, graveyard, host == null ? 0 : host.getCounters(CounterEnumType.P1P1));
    }

    private void run() {
        for (Case scenario : List.of(
                new Case("city-self", "City of Traitors", true, true),
                new Case("city-another", "City of Traitors", true, true),
                new Case("city-opponent", "City of Traitors", false, true),
                new Case("city-put", "City of Traitors", true, false),
                new Case("city-returned", "City of Traitors", true, true),
                new Case("horn-ours", "Horn of Greed", true, true),
                new Case("horn-theirs", "Horn of Greed", false, true),
                new Case("horn-put", "Horn of Greed", true, false),
                new Case("horn-removed", "Horn of Greed", true, true),
                new Case("wurm-ours", "Dirtcowl Wurm", true, true),
                new Case("wurm-theirs", "Dirtcowl Wurm", false, true),
                new Case("pangosaur", "Pangosaur", false, true))) {
            Game game = fixture();
            Player actor = game.getPlayers().get(1), other = game.getPlayers().get(0);
            boolean self = scenario.label().equals("city-self");
            if (!self) addCard(scenario.host(), scenario.ownHost() ? actor : other);
            Card land = addCardToZone(self ? scenario.host() : "Forest", actor, ZoneType.Hand);
            finish(game);
            if (scenario.play()) {
                actor.playLand(land, null);
            } else {
                game.getAction().moveToPlay(land, actor, null, AbilityKey.newMap());
            }
            finish(game);
            checkpoint(game, scenario, "announced", actor, other);
            if (scenario.label().equals("city-returned") || scenario.label().equals("horn-removed")) {
                Card bounced = game.getAction().moveToHand(find(actor, scenario.host()), null);
                if (scenario.label().equals("city-returned")) {
                    game.getAction().moveToPlay(bounced, actor, null, AbilityKey.newMap());
                }
                finish(game);
            }
            resolve(game);
            checkpoint(game, scenario, "resolved", actor, other);
        }
    }

    private static void landPermission(Game game, Player actor, Card probe, String stage) {
        long lands = actor.getCardsIn(ZoneType.Battlefield).stream().filter(Card::isLand).count();
        System.out.printf("TRACE played-land|fastbond|%s|%d|%d|%d|%b|%b%n", stage, game.getStack().size(),
                actor.getLife(), lands, actor.canPlayLand(probe, false, null), actor.getMaxLandPlaysInfinite());
    }

    private void runFastbond() {
        Game game = fixture();
        Player actor = game.getPlayers().get(1);
        Card host = addCard("Fastbond", actor);
        Card first = addCardToZone("Forest", actor, ZoneType.Hand);
        Card placed = addCardToZone("Forest", actor, ZoneType.Hand);
        Card second = addCardToZone("Forest", actor, ZoneType.Hand);
        Card third = addCardToZone("Forest", actor, ZoneType.Hand);
        Card probe = addCardToZone("Forest", actor, ZoneType.Hand);
        finish(game);
        landPermission(game, actor, probe, "ready");
        actor.playLand(first, null);
        finish(game);
        landPermission(game, actor, probe, "first");
        game.getAction().moveToPlay(placed, actor, null, AbilityKey.newMap());
        finish(game);
        landPermission(game, actor, probe, "put");
        actor.playLand(second, null);
        finish(game);
        landPermission(game, actor, probe, "second");
        resolve(game);
        landPermission(game, actor, probe, "second-resolved");
        actor.playLand(third, null);
        finish(game);
        game.getAction().moveToHand(host, null);
        finish(game);
        landPermission(game, actor, probe, "removed");
        resolve(game);
        landPermission(game, actor, probe, "third-resolved");
    }

    private static void placement(Game game, Player holder, String mode, String stage) {
        Card cove = find(holder, "Tranquil Cove");
        System.out.printf("TRACE played-land|burgeoning-%s|%s|%d|%d|%d|%b|%b%n", mode, stage,
                game.getStack().size(), holder.getLife(), holder.getCardsIn(ZoneType.Hand).size(),
                cove != null, cove != null && cove.isTapped());
    }

    private void runBurgeoning() {
        for (String mode : List.of("accept", "decline", "removed", "no-land", "ours", "put")) {
            Game game = fixture();
            Player actor = game.getPlayers().get(1), holder = game.getPlayers().get(mode.equals("ours") ? 1 : 0);
            Card host = addCard("Burgeoning", holder);
            holder.dangerouslySetController(new PlayerControllerAi(game, holder, holder.getLobbyPlayer()) {
                @Override
                public boolean confirmTrigger(WrappedAbility ability) {
                    return ability.isMandatory() || !mode.equals("decline");
                }
            });
            Card land = addCardToZone("Forest", actor, ZoneType.Hand);
            addCardToZone("Grizzly Bears", holder, ZoneType.Hand);
            if (!mode.equals("no-land")) addCardToZone("Tranquil Cove", holder, ZoneType.Hand);
            finish(game);
            if (mode.equals("put")) {
                game.getAction().moveToPlay(land, actor, null, AbilityKey.newMap());
            } else {
                actor.playLand(land, null);
            }
            finish(game);
            placement(game, holder, mode, "announced");
            if (mode.equals("removed")) {
                game.getAction().moveToHand(host, null);
                finish(game);
            }
            resolve(game);
            placement(game, holder, mode, "resolved");
        }
    }

    public static void main(String[] args) {
        try {
            var trace = new LandPlayTriggerTrace();
            trace.initializeModel();
            trace.run();
            trace.runFastbond();
            trace.runBurgeoning();
        } catch (Throwable problem) {
            problem.printStackTrace();
            System.exit(1);
        }
    }
}
