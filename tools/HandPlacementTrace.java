package forge.ai.simulation;

import forge.ai.PlayerControllerAi;
import forge.game.Game;
import forge.game.GameActionUtil;
import forge.game.ability.AbilityKey;
import forge.game.card.Card;
import forge.game.card.CardCollection;
import forge.game.phase.PhaseType;
import forge.game.player.DelayedReveal;
import forge.game.player.Player;
import forge.game.player.PlayerActionConfirmMode;
import forge.game.spellability.OptionalCost;
import forge.game.spellability.SpellAbility;
import forge.game.zone.ZoneType;
import java.util.List;
import java.util.Map;
import org.apache.commons.lang3.tuple.ImmutablePair;

public final class HandPlacementTrace extends SimulationTest {
    private record Case(String label, String spell, String chosen, int x, boolean kicked) {}

    private Game fixture(String chosen) {
        Game game = initAndCreateGame();
        Player actor = game.getPlayers().get(1), other = game.getPlayers().get(0);
        actor.setTeam(1);
        other.setTeam(0);
        for (int i = 0; i < 3; i++) {
            addCard("Forest", actor);
            addCard("Island", actor);
        }
        for (String name : List.of("Wastes", "Hill Giant", "Lightning Bolt", "Mountain")) {
            addCardToZone(name, actor, ZoneType.Library);
            addCardToZone("Island", other, ZoneType.Library);
        }
        actor.dangerouslySetController(new PlayerControllerAi(game, actor, actor.getLobbyPlayer()) {
            @Override
            public boolean confirmAction(SpellAbility spell, PlayerActionConfirmMode mode, String message,
                    List<String> options, Card shown, Map<String, Object> params) {
                if (mode == PlayerActionConfirmMode.ChangeZoneGeneral
                        && "Hand".equals(spell.getParam("Origin"))) return chosen != null;
                return super.confirmAction(spell, mode, message, options, shown, params);
            }

            @Override
            public Card chooseSingleCardForZoneChange(ZoneType destination, List<ZoneType> origin,
                    SpellAbility spell, CardCollection cards, DelayedReveal reveal, String prompt,
                    boolean optional, Player decider) {
                if (origin.contains(ZoneType.Hand) && destination == ZoneType.Battlefield) {
                    return cards.stream().filter(card -> card.getName().equals(chosen)).findFirst().orElse(null);
                }
                return super.chooseSingleCardForZoneChange(destination, origin, spell, cards, reveal, prompt, optional, decider);
            }

            @Override
            public ImmutablePair<CardCollection, CardCollection> arrangeForScry(CardCollection look) {
                if (look.size() != 2) throw new AssertionError(look);
                return ImmutablePair.of(new CardCollection(look.get(0)), new CardCollection(look.get(1)));
            }
        });
        game.getPhaseHandler().devModeSet(PhaseType.MAIN1, actor);
        finish(game);
        return game;
    }

    private static void finish(Game game) {
        game.getAction().checkStateEffects(true);
        while (game.getStack().addAllTriggeredAbilitiesToStack()) {
            // Announcement can add more triggered abilities.
        }
    }

    private static void resolve(Game game) {
        while (!game.getStack().isEmpty()) {
            game.getStack().resolveStack();
            finish(game);
        }
    }

    private static void checkpoint(Game game, String label, String stage, String placed) {
        Player actor = game.getPlayers().get(1);
        Card found = actor.getCardsIn(ZoneType.Battlefield).stream()
                .filter(card -> card.getName().equals(placed)).findFirst().orElse(null);
        int plays = Math.max(0, actor.getMaxLandPlays() - actor.getLandsPlayedThisTurn());
        System.out.printf("TRACE hand-placement|%s|%s|%d|%d|%d|%b|%b|%d|%d%n", label, stage,
                game.getStack().size(), actor.getCardsIn(ZoneType.Hand).size(), actor.getCardsIn(ZoneType.Library).size(),
                found != null, found != null && found.isTapped(), plays, actor.getScryThisTurn());
    }

    private static void cast(Player actor, SpellAbility ability, int x, boolean kicked) {
        cast(actor, ability, x, kicked, null);
    }

    private static void cast(Player actor, SpellAbility ability, int x, boolean kicked, Card target) {
        ability.setActivatingPlayer(actor);
        if (kicked) {
            var costs = GameActionUtil.getOptionalCostValues(ability).stream()
                    .filter(cost -> cost.getType() == OptionalCost.Kicker1).toList();
            if (costs.isEmpty()) throw new AssertionError("missing kicker");
            ability = GameActionUtil.addOptionalCosts(ability, costs);
        }
        if (x != 0) ability.setXManaCostPaid(x);
        if (!((PlayerControllerAi) actor.getController()).playWithRollback(ability, cast -> {
            if (x != 0) cast.setXManaCostPaid(x);
            if (target != null) {
                cast.resetTargets();
                cast.getTargets().add(target);
            }
        })) throw new AssertionError("Could not cast " + ability);
        finish(actor.getGame());
    }

    private void runTargeted() {
        for (String spellName : List.of("Broken Bond", "Swell of Growth")) {
            boolean bond = spellName.equals("Broken Bond");
            for (boolean reenter : List.of(false, true)) {
                Game game = fixture("Wastes");
                Player actor = game.getPlayers().get(1), other = game.getPlayers().get(0);
                Card target = addCard(bond ? "Sol Ring" : "Grizzly Bears", other);
                addCardToZone("Wastes", actor, ZoneType.Hand);
                Card spell = addCardToZone(spellName, actor, ZoneType.Hand);
                cast(actor, spell.getFirstSpellAbility(), 0, false, target);
                String label = (bond ? "bond" : "swell") + (reenter ? "-returned" : "-legal");
                checkpoint(game, label, "announced", "Wastes");
                if (reenter) {
                    Card bounced = game.getAction().moveToHand(target, null);
                    game.getAction().moveToPlay(bounced, other, null, AbilityKey.newMap());
                    finish(game);
                }
                resolve(game);
                checkpoint(game, label, "resolved", "Wastes");
            }
        }
    }

    private void run() {
        for (Case scenario : List.of(
                new Case("spiral", "Growth Spiral", "Wastes", 0, false),
                new Case("decline", "Growth Spiral", null, 0, false),
                new Case("eureka", "Eureka Moment", "Wastes", 0, false),
                new Case("paradox", "Embrace the Paradox", "Wastes", 0, false),
                new Case("lessons", "Lessons from Life", "Wastes", 0, false),
                new Case("matter", "Mind into Matter", "Grizzly Bears", 2, false),
                new Case("joint", "Joint Exploration", "Wastes", 0, false),
                new Case("joint-kicked", "Joint Exploration", "Wastes", 0, true))) {
            Game game = fixture(scenario.chosen());
            Player actor = game.getPlayers().get(1);
            if (!scenario.label().startsWith("joint")) addCardToZone("Grizzly Bears", actor, ZoneType.Hand);
            Card spell = addCardToZone(scenario.spell(), actor, ZoneType.Hand);
            cast(actor, spell.getFirstSpellAbility(), scenario.x(), scenario.kicked());
            String placed = scenario.label().equals("matter") ? "Grizzly Bears" : "Wastes";
            checkpoint(game, scenario.label(), "announced", placed);
            resolve(game);
            checkpoint(game, scenario.label(), "resolved", placed);
        }

        Game game = fixture("Wastes");
        Player actor = game.getPlayers().get(1);
        Card gretchen = addCard("Gretchen Titchwillow", actor);
        SpellAbility ability = gretchen.getSpellAbilities().stream().filter(SpellAbility::isActivatedAbility)
                .findFirst().orElseThrow();
        cast(actor, ability, 0, false);
        checkpoint(game, "gretchen", "announced", "Wastes");
        game.getAction().moveToHand(gretchen, null);
        finish(game);
        resolve(game);
        checkpoint(game, "gretchen", "resolved", "Wastes");

        for (String name : List.of("Explore", "Urban Evolution")) {
            Game bonusGame = fixture(null);
            Player player = bonusGame.getPlayers().get(1);
            String label = name.equals("Explore") ? "explore" : "urban";
            Card first = addCardToZone("Forest", player, ZoneType.Hand);
            Card second = addCardToZone("Forest", player, ZoneType.Hand);
            Card third = addCardToZone("Forest", player, ZoneType.Hand);
            Card spell = addCardToZone(name, player, ZoneType.Hand);
            player.playLand(first, null);
            cast(player, spell.getFirstSpellAbility(), 0, false);
            checkpoint(bonusGame, label, "announced", "Wastes");
            resolve(bonusGame);
            checkpoint(bonusGame, label, "resolved", "Wastes");
            if (!player.canPlayLand(second, false, null)) throw new AssertionError(name);
            player.playLand(second, null);
            if (player.canPlayLand(third, false, null)) throw new AssertionError(name);
            checkpoint(bonusGame, label, "used", "Wastes");
        }
    }

    public static void main(String[] args) {
        try {
            var trace = new HandPlacementTrace();
            trace.initializeModel();
            trace.run();
            trace.runTargeted();
        } catch (Throwable problem) {
            problem.printStackTrace();
            System.exit(1);
        }
    }
}
