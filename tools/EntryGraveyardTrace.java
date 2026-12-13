package forge.ai.simulation;

import forge.ai.ComputerUtil;
import forge.ai.PlayerControllerAi;
import forge.game.Game;
import forge.game.ability.AbilityKey;
import forge.game.card.Card;
import forge.game.phase.PhaseType;
import forge.game.player.Player;
import forge.game.spellability.SpellAbility;
import forge.game.trigger.WrappedAbility;
import forge.game.zone.ZoneType;
import java.util.ArrayList;
import java.util.List;
import java.util.stream.Collectors;

public final class EntryGraveyardTrace extends SimulationTest {
    private record Scenario(String name, String entrant, int owner, List<String> targets, boolean accept) {}

    private static String cards(Player player, ZoneType zone) {
        var names = player.getCardsIn(zone).stream().map(Card::getName);
        return (zone == ZoneType.Library ? names : names.sorted()).collect(Collectors.joining(","));
    }

    private static String summary(Player player) {
        return player.getCardsIn(ZoneType.Battlefield).stream()
                .filter(card -> !card.getName().equals("Plains"))
                .map(card -> card.getName() + (card.isTapped() ? "/T" : ""))
                .sorted().collect(Collectors.joining(",")) + "|" + cards(player, ZoneType.Graveyard)
                + "|" + cards(player, ZoneType.Hand) + "|" + cards(player, ZoneType.Exile)
                + "|" + cards(player, ZoneType.Library);
    }

    private static void trace(Scenario scenario, String step, Game game, Player actor, Player opponent) {
        System.out.printf("TRACE entry-graveyard|%s|%s|%d|%s|%s%n", scenario.name(), step,
                game.getStack().size(), summary(actor), summary(opponent));
    }

    private static void finish(Game game) {
        game.getAction().checkStateEffects(true);
        while (game.getStack().addAllTriggeredAbilitiesToStack()) {
            // Announcement can cause additional triggers.
        }
    }

    private void run(Scenario scenario) {
        Game game = initAndCreateGame();
        Player actor = game.getPlayers().get(1), opponent = game.getPlayers().get(0);
        actor.setTeam(1);
        opponent.setTeam(0);
        for (Player player : List.of(actor, opponent)) {
            player.setLife(20, null);
            addCardToZone("Forest", player, ZoneType.Library);
            addCardToZone("Mountain", player, ZoneType.Library);
            addCards("Plains", 5, player);
        }
        boolean noTarget = scenario.name().equals("no-legal-target");
        boolean notCast = scenario.name().equals("not-cast");
        var ownYard = noTarget ? List.of("Shock", "Grizzly Bears")
                : List.of("Shock", "Divination", "Grizzly Bears", "Llanowar Elves", "Forest", "Island");
        for (String card : ownYard) addCardToZone(card, actor, ZoneType.Graveyard);
        for (String card : List.of("Shock", "Hill Giant", "Grizzly Bears", "Divination")) {
            addCardToZone(card, opponent, ZoneType.Graveyard);
        }
        Player owner = scenario.owner() == 1 ? actor : opponent;
        List<Card> targets = new ArrayList<>();
        for (String name : scenario.targets()) {
            targets.add(owner.getCardsIn(ZoneType.Graveyard).stream()
                    .filter(card -> card.getName().equals(name)).findFirst().orElseThrow());
        }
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
                        boolean legal = List.of(actor, opponent).stream()
                                .flatMap(p -> p.getCardsIn(ZoneType.Graveyard).stream())
                                .anyMatch(ability::canTarget);
                        if (legal) throw new AssertionError("Unexpected legal target for " + scenario);
                        super.orderAndPlaySimultaneousSa(List.of(ability));
                        continue;
                    }
                    ability.resetTargets();
                    for (Card target : targets) {
                        if (!ability.canTarget(target)) throw new AssertionError("Illegal target " + target);
                        ability.getTargets().add(target);
                    }
                    if (!ComputerUtil.playStack(ability, actor, game)) {
                        throw new AssertionError("Could not announce " + ability);
                    }
                }
            }
        });
        game.getPhaseHandler().devModeSet(PhaseType.MAIN1, actor);
        Card host = addCardToZone(scenario.entrant(), actor, ZoneType.Hand);
        if (scenario.name().equals("cast-to-reanimate") || scenario.name().equals("partial-resolution")) {
            SpellAbility spell = host.getFirstSpellAbility();
            spell.setActivatingPlayer(actor);
            if (!((PlayerControllerAi) actor.getController()).playWithRollback(spell, action -> {})) {
                throw new AssertionError("Could not cast " + host);
            }
            game.getStack().resolveStack();
        } else {
            game.getAction().moveToPlay(host, actor, null, AbilityKey.newMap());
        }
        finish(game);
        if (game.getStack().size() != (noTarget || notCast ? 0 : 1) || confirmations[0] != 0) {
            throw new AssertionError("Unexpected announcement for " + scenario);
        }
        trace(scenario, "announced", game, actor, opponent);
        if (noTarget || notCast) return;
        if (scenario.name().equals("new-visit") || scenario.name().equals("partial-resolution")) {
            Card moved = game.getAction().moveToHand(targets.getFirst(), null);
            if (scenario.name().equals("new-visit")) {
                moved = game.getAction().moveToPlay(moved, owner, null, AbilityKey.newMap());
                game.getAction().moveToGraveyard(moved, null);
            }
        }
        game.getStack().resolveStack();
        finish(game);
        int expectedPrompts = switch (scenario.name()) {
            case "hand", "decline", "top", "two-to-hand", "steal" -> 1;
            default -> 0;
        };
        if (confirmations[0] != expectedPrompts) {
            throw new AssertionError("Unexpected number of confirmations for " + scenario);
        }
        trace(scenario, "resolved", game, actor, opponent);
    }

    public static void main(String[] args) {
        try {
            var trace = new EntryGraveyardTrace();
            trace.initializeModel();
            for (Scenario scenario : List.of(
                    new Scenario("hand", "Anarchist", 1, List.of("Divination"), true),
                    new Scenario("decline", "Anarchist", 1, List.of("Divination"), false),
                    new Scenario("no-legal-target", "Anarchist", 1, List.of(), true),
                    new Scenario("top", "Bloodwater Entity", 1, List.of("Shock"), true),
                    new Scenario("bottom", "Vessel of Endless Rest", 2, List.of("Shock"), true),
                    new Scenario("exile", "Disposal Mummy", 2, List.of("Shock"), true),
                    new Scenario("no-targets-selected", "Swiftgear Drake", 2, List.of(), true),
                    new Scenario("two-to-hand", "Tilling Treefolk", 1, List.of("Forest", "Island"), true),
                    new Scenario("one-graveyard", "Griffnaut Tracker", 2, List.of("Grizzly Bears", "Shock"), true),
                    new Scenario("cast-to-reanimate", "Sigardian Savior", 1, List.of("Grizzly Bears", "Llanowar Elves"), true),
                    new Scenario("not-cast", "Sigardian Savior", 1, List.of(), true),
                    new Scenario("partial-resolution", "Sigardian Savior", 1, List.of("Grizzly Bears", "Llanowar Elves"), true),
                    new Scenario("new-visit", "Gravedigger", 1, List.of("Grizzly Bears"), true),
                    new Scenario("steal", "Sepulchral Primordial", 2, List.of("Hill Giant"), true))) {
                trace.run(scenario);
            }
        } catch (Throwable error) {
            error.printStackTrace();
            System.exit(1);
        }
    }
}
