package forge.ai.simulation;

import forge.ai.ComputerUtil;
import forge.ai.PlayerControllerAi;
import forge.game.Game;
import forge.game.GameEntity;
import forge.game.ability.AbilityKey;
import forge.game.card.Card;
import forge.game.phase.PhaseType;
import forge.game.player.Player;
import forge.game.spellability.SpellAbility;
import forge.game.trigger.WrappedAbility;
import forge.game.zone.ZoneType;
import java.util.List;
import java.util.stream.Collectors;

public final class OptionalEntryTrace extends SimulationTest {
    private record Scenario(String name, String resident, String entrant, String victim, boolean accept) {}

    private static String summary(Player player) {
        String board = player.getCardsIn(ZoneType.Battlefield).stream()
                .map(card -> card.getName() + "=" + (card.isTapped() ? "T" : "U") + ":"
                        + (card.isCreature() ? card.getNetPower() + "/" + card.getNetToughness() : "-"))
                .sorted().collect(Collectors.joining(","));
        return player.getLife() + "|" + board + "|" + player.getCardsIn(ZoneType.Hand).size()
                + "|" + player.getCardsIn(ZoneType.Graveyard).size() + "|" + player.getCardsIn(ZoneType.Exile).size();
    }

    private static void trace(Scenario scenario, String step, Game game, Player actor, Player opponent) {
        System.out.printf("TRACE optional-entry|%s|%s|%d|%s|%s%n", scenario.name(), step,
                game.getStack().size(), summary(actor), summary(opponent));
    }

    private static void finish(Game game) {
        game.getAction().checkStateEffects(true);
        while (game.getStack().addAllTriggeredAbilitiesToStack()) {
            // Announcement can add more triggered abilities.
        }
    }

    private void run(Scenario scenario) {
        Game game = initAndCreateGame();
        Player actor = game.getPlayers().get(1), opponent = game.getPlayers().get(0);
        actor.setTeam(1);
        opponent.setTeam(0);
        actor.setLife(20, null);
        opponent.setLife(20, null);
        game.getPhaseHandler().devModeSet(PhaseType.MAIN1, actor);
        if (scenario.resident() != null) {
            Card resident = game.getAction().moveToPlay(
                    addCardToZone(scenario.resident(), actor, ZoneType.Hand), actor, null, AbilityKey.newMap());
            finish(game);
            while (!game.getStack().isEmpty()) {
                game.getStack().resolveStack();
                finish(game);
            }
            if (scenario.name().equals("untap")) resident.setTapped(true);
        }
        Card victim = addCard(scenario.victim(), opponent);
        GameEntity target = scenario.name().equals("damage") ? opponent : victim;
        List<? extends GameEntity> targets = switch (scenario.name()) {
            case "exile-none" -> List.of();
            case "exile-two" -> List.of(victim, addCard("Vulshok Morningstar", opponent));
            default -> List.of(target);
        };
        boolean noTarget = scenario.name().equals("no-target");
        int[] confirmations = {0};
        actor.dangerouslySetController(new PlayerControllerAi(game, actor, actor.getLobbyPlayer()) {
            @Override
            public boolean confirmTrigger(WrappedAbility ability) {
                confirmations[0]++;
                return scenario.accept();
            }

            @Override
            public void orderAndPlaySimultaneousSa(List<SpellAbility> abilities) {
                for (SpellAbility ability : abilities) {
                    if (noTarget) {
                        boolean legal = opponent.getCardsIn(ZoneType.Battlefield).stream()
                                .anyMatch(ability::canTarget);
                        if (legal) throw new AssertionError("Unexpected legal target");
                        super.orderAndPlaySimultaneousSa(List.of(ability));
                        continue;
                    }
                    if (ability.usesTargeting()) {
                        ability.resetTargets();
                        for (GameEntity selected : targets) {
                            if (!ability.canTarget(selected)) throw new AssertionError("Illegal target " + selected);
                            ability.getTargets().add(selected);
                        }
                    }
                    if (!ComputerUtil.playStack(ability, actor, game)) {
                        throw new AssertionError("Could not announce " + ability);
                    }
                }
            }
        });
        Card entrant = addCardToZone(scenario.entrant(), actor, ZoneType.Hand);
        entrant = game.getAction().moveToPlay(entrant, actor, null, AbilityKey.newMap());
        finish(game);
        if (game.getStack().size() != (noTarget ? 0 : 1) || confirmations[0] != 0) {
            throw new AssertionError("Unexpected announcement for " + scenario);
        }
        trace(scenario, "announced", game, actor, opponent);
        if (noTarget) return;
        if (scenario.name().equals("target-reenters")) {
            Card moved = game.getAction().moveToHand(victim, null);
            game.getAction().moveToPlay(moved, opponent, null, AbilityKey.newMap());
        } else if (scenario.name().equals("source-leaves")) {
            game.getAction().moveToHand(entrant, null);
        }
        game.getStack().resolveStack();
        finish(game);
        int expectedPrompts = (scenario.name().equals("target-reenters") || scenario.name().startsWith("exile-")) ? 0 : 1;
        if (game.getStack().size() != 0 || confirmations[0] != expectedPrompts) {
            throw new AssertionError("Unexpected resolution for " + scenario);
        }
        trace(scenario, "resolved", game, actor, opponent);
    }

    public static void main(String[] args) {
        try {
            var trace = new OptionalEntryTrace();
            trace.initializeModel();
            for (Scenario scenario : List.of(
                    new Scenario("destroy", null, "Reclamation Sage", "Bonesplitter", true),
                    new Scenario("decline-destroy", null, "Acid Web Spider", "Bonesplitter", false),
                    new Scenario("no-target", null, "Acid Web Spider", "Grizzly Bears", true),
                    new Scenario("destroy-on-other-entry", "Aura Shards", "Llanowar Elves", "Bonesplitter", true),
                    new Scenario("bounce", null, "Angler Drake", "Grizzly Bears", true),
                    new Scenario("target-reenters", null, "Angler Drake", "Grizzly Bears", true),
                    new Scenario("source-leaves", null, "Angler Drake", "Grizzly Bears", true),
                    new Scenario("exile-two", null, "Angel of the Ruins", "Bonesplitter", true),
                    new Scenario("exile-none", null, "Angel of the Ruins", "Bonesplitter", true),
                    new Scenario("tap", null, "Leonin Snarecaster", "Grizzly Bears", true),
                    new Scenario("decline-tap", null, "Leonin Snarecaster", "Grizzly Bears", false),
                    new Scenario("untap", "Battered Golem", "Bonesplitter", "Grizzly Bears", true),
                    new Scenario("decline-counter", null, "Bojuka Brigand", "Grizzly Bears", false),
                    new Scenario("counter", null, "Bojuka Brigand", "Grizzly Bears", true),
                    new Scenario("target-counter", null, "Oath of the Ancient Wood", "Grizzly Bears", true),
                    new Scenario("damage", "Cosi's Ravager", "Forest", "Grizzly Bears", true),
                    new Scenario("decline-pump", "Caustic Crawler", "Forest", "Grizzly Bears", false),
                    new Scenario("pump", "Caustic Crawler", "Forest", "Grizzly Bears", true))) {
                trace.run(scenario);
            }
        } catch (Throwable error) {
            error.printStackTrace();
            System.exit(1);
        }
    }
}
