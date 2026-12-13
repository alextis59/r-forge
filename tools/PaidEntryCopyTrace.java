package forge.ai.simulation;

import forge.ai.PlayerControllerAi;
import forge.game.Game;
import forge.game.GameEntity;
import forge.game.card.Card;
import forge.game.phase.PhaseType;
import forge.game.player.DelayedReveal;
import forge.game.player.Player;
import forge.game.spellability.SpellAbility;
import forge.game.zone.ZoneType;
import forge.util.collect.FCollectionView;
import java.util.ArrayList;
import java.util.Collections;
import java.util.List;
import java.util.Map;
import java.util.function.Consumer;

public final class PaidEntryCopyTrace extends SimulationTest {
    private static final String ULTRON = "Ultron, Artificial Malevolence";

    private static Player actor(Game game) { return game.getPlayers().get(1); }
    private static Player opponent(Game game) { return game.getPlayers().get(0); }

    private static void finish(Game game) {
        game.getAction().checkStateEffects(true);
        while (game.getStack().addAllTriggeredAbilitiesToStack()) { }
    }

    private static void resolve(Game game) {
        game.getStack().resolveStack();
        finish(game);
    }

    private int cast(Player player, String name, Consumer<SpellAbility> choice) {
        var cast = addCardToZone(name, player, ZoneType.Hand).getFirstSpellAbility();
        cast.setActivatingPlayer(player);
        if (!((PlayerControllerAi) player.getController()).playWithRollback(cast, choice)) {
            throw new AssertionError("Could not cast " + name);
        }
        finish(player.getGame());
        return cast.getHostCard().getId();
    }

    private static void choose(Player player, boolean decline, Card template) {
        Game game = player.getGame();
        var controller = new PlayerControllerAi(game, player, player.getLobbyPlayer()) {
            @Override
            public void playSpellAbilityNoStack(SpellAbility spell, boolean chooseTargets) {
                if (!decline || !spell.isTrigger() || !spell.getHostCard().getName().equals(ULTRON)) {
                    super.playSpellAbilityNoStack(spell, chooseTargets);
                }
            }

            @Override
            public <T extends GameEntity> T chooseSingleEntityForEffect(FCollectionView<T> options,
                    DelayedReveal reveal, SpellAbility spell, String title, boolean optional,
                    Player targetedPlayer, Map<String, Object> params) {
                for (T option : options) {
                    if (option == template) return option;
                }
                return super.chooseSingleEntityForEffect(options, reveal, spell, title, optional,
                        targetedPlayer, params);
            }
        };
        player.addController(game.getNextTimestamp(), player, controller, false);
    }

    private static String body(Card card) {
        String stats = card.isCreature() ? card.getNetPower() + "/" + card.getNetToughness() : "-";
        return card.getName() + ":" + stats + ":" + bit(card.isArtifact())
                + bit(card.getType().hasSubtype("Robot")) + bit(card.getType().hasSubtype("Villain"));
    }

    private static int bit(boolean value) { return value ? 1 : 0; }

    private static void trace(Game game, String scenario, String step, int id) {
        Card found = game.findById(id);
        List<String> tokens = new ArrayList<>();
        for (Card card : actor(game).getCardsIn(ZoneType.Battlefield)) {
            if (card.isToken()) tokens.add(body(card));
        }
        Collections.sort(tokens);
        System.out.printf("TRACE paid-entry-copy|%s|%s|%d|%s|%s|%d%n",
                scenario, step, game.getStack().size(), found.getZone().getZoneType(),
                String.join(",", tokens), actor(game).getLife());
    }

    private void run() {
        for (String scenario : List.of("ring", "doubled", "creature", "unaffordable", "declined",
                "entrant-removed", "source-removed", "changed-copy", "sacrifice-for-mana",
                "opponent-entry", "self-entry")) {
            Game game = initAndCreateGame();
            Player player = actor(game), other = opponent(game);
            player.setTeam(1);
            other.setTeam(0);
            game.getPhaseHandler().devModeSet(PhaseType.MAIN1, player);
            Card source = scenario.equals("self-entry") ? null : addCard(ULTRON, player);
            if (scenario.equals("doubled")) addCard("Doubling Season", player);
            if (scenario.equals("ring")) addCard("Soul Warden", player);
            if (scenario.equals("declined")) choose(player, true, null);
            int mana = switch (scenario) {
                case "self-entry", "entrant-removed" -> 3;
                case "creature", "changed-copy" -> 2;
                case "sacrifice-for-mana" -> 0;
                default -> 1;
            };
            addCards("Island", mana, player);
            boolean creature = List.of("creature", "unaffordable", "changed-copy").contains(scenario);
            boolean opponentEnters = scenario.equals("opponent-entry");
            if (opponentEnters) game.getPhaseHandler().devModeSet(PhaseType.MAIN1, other);
            String name = source == null ? ULTRON : creature || opponentEnters ? "Ornithopter"
                    : scenario.equals("sacrifice-for-mana") ? "Black Lotus" : "Sol Ring";
            int id = cast(opponentEnters ? other : player, name, ability -> {});
            resolve(game);
            trace(game, scenario, "entered", id);
            switch (scenario) {
                case "entrant-removed" -> {
                    addCards("Plains", 2, other);
                    cast(other, "Disenchant", ability -> ability.getTargets().add(game.findById(id)));
                    resolve(game);
                    trace(game, scenario, "responded", id);
                }
                case "source-removed" -> {
                    addCards("Swamp", 3, other);
                    cast(other, "Murder", ability -> ability.getTargets().add(source));
                    resolve(game);
                    trace(game, scenario, "responded", id);
                }
                case "changed-copy" -> {
                    choose(other, false, addCard("Grizzly Bears", other));
                    addCards("Island", 2, other);
                    addCard("Forest", other);
                    cast(other, "Cytoshape", ability -> ability.getTargets().add(game.findById(id)));
                    resolve(game);
                    trace(game, scenario, "responded", id);
                }
                case "sacrifice-for-mana" -> {
                    Card lotus = game.findById(id);
                    SpellAbility activation = lotus.getManaAbilities().iterator().next();
                    activation.setActivatingPlayer(player);
                    if (!((PlayerControllerAi) player.getController()).playWithRollback(activation, ability -> {})) {
                        throw new AssertionError("Could not activate Black Lotus");
                    }
                    finish(game);
                    trace(game, scenario, "responded", id);
                }
                default -> { }
            }
            if (!game.getStack().isEmpty()) resolve(game);
            trace(game, scenario, "resolved", id);
            if (scenario.equals("ring")) {
                Card token = player.getCardsIn(ZoneType.Battlefield).stream()
                        .filter(Card::isToken).findFirst().orElseThrow();
                choose(player, true, token);
                addCards("Island", 4, player);
                int steel = cast(player, "Sculpting Steel", ability -> {});
                resolve(game);
                trace(game, scenario, "copied-token", steel);
                System.out.printf("TRACE paid-entry-copy|ring|steel-values|%s%n",
                        body(game.findById(steel)));
            }
        }
    }

    public static void main(String[] args) {
        try {
            var trace = new PaidEntryCopyTrace();
            trace.initializeModel();
            trace.run();
        } catch (Throwable error) {
            error.printStackTrace();
            System.exit(1);
        }
        System.exit(0);
    }
}
