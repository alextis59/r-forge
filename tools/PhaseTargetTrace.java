package forge.ai.simulation;

import forge.ai.ComputerUtil;
import forge.ai.PlayerControllerAi;
import forge.game.Game;
import forge.game.ability.AbilityKey;
import forge.game.card.Card;
import forge.game.card.CounterEnumType;
import forge.game.keyword.Keyword;
import forge.game.phase.PhaseType;
import forge.game.player.Player;
import forge.game.spellability.SpellAbility;
import forge.game.trigger.TriggerType;
import forge.game.zone.ZoneType;
import java.util.List;
import java.util.function.Consumer;

public final class PhaseTargetTrace extends SimulationTest {
    private Game fixture(String[] own, String[] opponents) {
        Game game = initAndCreateGame();
        Player player = game.getPlayers().get(1), other = game.getPlayers().get(0);
        player.setTeam(1);
        other.setTeam(0);
        game.getPhaseHandler().devModeSet(PhaseType.MAIN1, player);
        for (String name : own) {
            addCard(name, player);
        }
        for (String name : opponents) {
            addCard(name, other);
        }
        for (Player p : List.of(player, other)) {
            addCardToZone("Plains", p, ZoneType.Library);
            addCardToZone("Mountain", p, ZoneType.Library);
            p.getZone(ZoneType.Battlefield).resetCardsAddedThisTurn();
        }
        return game;
    }

    private static Card find(Player player, String name) {
        return player.getCardsIn(ZoneType.Battlefield).stream()
                .filter(card -> card.getName().equals(name)).findFirst().orElseThrow();
    }

    private static String board(Player player) {
        return String.join(",", player.getCreaturesInPlay().stream()
                .map(c -> c.getName() + "=" + c.getNetPower() + "/" + c.getNetToughness()
                        + "/" + c.getCounters(CounterEnumType.P1P1) + (c.hasKeyword(Keyword.MENACE) ? "m" : ""))
                .sorted().toList());
    }

    private static void trace(Game game, String scenario, String step) {
        System.out.printf("TRACE phase-target|%s|%s|%d|%s|%s%n", scenario, step, game.getStack().size(),
                board(game.getPlayers().get(1)), board(game.getPlayers().get(0)));
    }

    private static void choose(Player player, String host, List<Card> targets) {
        Game game = player.getGame();
        player.dangerouslySetController(new PlayerControllerAi(game, player, player.getLobbyPlayer()) {
            @Override
            public void orderAndPlaySimultaneousSa(List<SpellAbility> abilities) {
                for (SpellAbility ability : abilities) {
                    if (ability.getHostCard().getName().equals(host) && ability.usesTargeting()) {
                        ability.resetTargets();
                        for (Card target : targets) {
                            if (!ability.canTarget(target)) {
                                throw new AssertionError("Illegal reference target " + target);
                            }
                            ability.getTargets().add(target);
                        }
                        if (!ComputerUtil.playStack(ability, player, game)) {
                            throw new AssertionError("Could not announce " + ability);
                        }
                    } else {
                        super.orderAndPlaySimultaneousSa(List.of(ability));
                    }
                }
            }
        });
    }

    private static void finish(Game game) {
        game.getAction().checkStateEffects(true);
        while (game.getStack().addAllTriggeredAbilitiesToStack()) {
            // Going on the stack can trigger ward.
        }
    }

    private static void beginCombat(Game game) {
        Player player = game.getPlayers().get(1);
        game.getPhaseHandler().devModeSet(PhaseType.COMBAT_BEGIN, player);
        game.getAction().checkStateEffects(true);
        game.getTriggerHandler().runTrigger(TriggerType.Phase, AbilityKey.mapFromPlayer(player), false);
        finish(game);
    }

    private static void resolve(Game game) {
        while (!game.getStack().isEmpty()) {
            game.getStack().resolveStack();
            finish(game);
        }
    }

    private static void cast(Player player, Card card, Consumer<SpellAbility> choice) {
        SpellAbility spell = card.getFirstSpellAbility();
        spell.setActivatingPlayer(player);
        if (!((PlayerControllerAi) player.getController()).playWithRollback(spell, choice)) {
            throw new AssertionError("Could not cast " + spell);
        }
    }

    private void aspirant() {
        for (String mode : List.of("held", "returned")) {
            Game game = fixture(new String[] { "Luminarch Aspirant", "Grizzly Bears", "Rumbling Baloth" },
                    new String[] { "Silvercoat Lion" });
            Player player = game.getPlayers().get(1);
            Card bear = find(player, "Grizzly Bears");
            choose(player, "Luminarch Aspirant", List.of(bear));
            beginCombat(game);
            trace(game, "aspirant-" + mode, "announced");
            if (mode.equals("returned")) {
                Card inHand = game.getAction().moveToHand(bear, null);
                game.getAction().moveToPlay(inHand, player, null, AbilityKey.newMap());
            }
            resolve(game);
            trace(game, "aspirant-" + mode, "resolved");
        }
    }

    private void bishop() {
        String bishop = "Agent Bishop, Man in Black";
        for (String mode : List.of("none", "partial", "ward")) {
            Game game = fixture(new String[] { bishop, "Grizzly Bears", "Silvercoat Lion" },
                    new String[] { "Tolarian Terror" });
            Player player = game.getPlayers().get(1), opponent = game.getPlayers().get(0);
            Card bear = find(player, "Grizzly Bears"), lion = find(player, "Silvercoat Lion");
            choose(player, bishop, switch (mode) {
                case "partial" -> List.of(bear, lion);
                case "ward" -> List.of(bear, find(opponent, "Tolarian Terror"));
                default -> List.of();
            });
            beginCombat(game);
            trace(game, "bishop-" + mode, "announced");
            if (mode.equals("partial")) {
                game.getAction().exile(lion, null, AbilityKey.newMap());
            }
            resolve(game);
            trace(game, "bishop-" + mode, "resolved");
        }
    }

    private void sourcePower() {
        for (String mode : List.of("captain", "ouroboroid")) {
            String source = mode.equals("captain") ? "Brambleguard Captain" : "Ouroboroid";
            Game game = fixture(new String[] { source, "Slippery Bogle", "Forest" },
                    new String[] { "Grizzly Bears" });
            Player player = game.getPlayers().get(1);
            if (mode.equals("captain")) {
                choose(player, source, List.of(find(player, "Slippery Bogle")));
            }
            beginCombat(game);
            trace(game, mode, "announced");
            cast(player, addCardToZone("Giant Growth", player, ZoneType.Hand),
                    ability -> ability.getTargets().add(find(player, source)));
            resolve(game);
            trace(game, mode, "resolved");
        }
    }

    private void celebration() {
        for (int entries : List.of(1, 2)) {
            String source = "Belligerent of the Ball";
            Game game = fixture(new String[] { source, "Grizzly Bears" }, new String[] {});
            Player player = game.getPlayers().get(1);
            for (String name : List.of("Memnite", "Ornithopter").subList(0, entries)) {
                cast(player, addCardToZone(name, player, ZoneType.Hand), ability -> {});
                resolve(game);
                game.getAction().exile(find(player, name), null, AbilityKey.newMap());
            }
            choose(player, source, List.of(find(player, "Grizzly Bears")));
            beginCombat(game);
            trace(game, "celebration-" + entries, "announced");
            resolve(game);
            trace(game, "celebration-" + entries, "resolved");
        }
    }

    public static void main(String[] args) {
        try {
            PhaseTargetTrace trace = new PhaseTargetTrace();
            trace.initializeModel();
            trace.aspirant();
            trace.bishop();
            trace.sourcePower();
            trace.celebration();
        } catch (Throwable error) {
            error.printStackTrace();
            System.exit(1);
        }
        System.exit(0);
    }
}
