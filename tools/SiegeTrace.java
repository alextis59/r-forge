package forge.ai.simulation;

import forge.ai.PlayerControllerAi;
import forge.game.Game;
import forge.game.card.Card;
import forge.game.card.CounterEnumType;
import forge.game.combat.Combat;
import forge.game.phase.PhaseType;
import forge.game.player.Player;
import forge.game.player.PlayerActionConfirmMode;
import forge.game.spellability.SpellAbility;
import forge.game.zone.ZoneType;
import java.util.List;
import java.util.Map;
import java.util.function.Consumer;
import java.util.stream.Stream;

public final class SiegeTrace extends SimulationTest {
    private static final String FRONT = "Invasion of Zendikar";
    private static final String BACK = "Awakened Skyclave";

    private static String names(Stream<Card> cards) {
        return String.join(",", cards.map(Card::getName).sorted().toList());
    }

    private static void trace(Game game, Player owner, Player defender, String mode, String step) {
        Card body = owner.getCardsIn(ZoneType.Battlefield).stream()
                .filter(c -> List.of(FRONT, BACK).contains(c.getName())).findFirst().orElse(null);
        SpellAbility top = game.getStack().isEmpty() ? null : game.getStack().peekAbility();
        System.out.printf("TRACE siege|%s|%s|%d|%s|%d|%b|%b|%s|%s|%s|%s|%s%n",
                mode, step, game.getStack().size(), body == null ? "-" : body.getName(),
                body == null ? 0 : body.getCounters(CounterEnumType.DEFENSE),
                body != null && body.getProtectingPlayer() == defender, body != null && body.isLand(),
                top != null && top.isSpell() ? top.getHostCard().getName() : "-",
                names(owner.getCardsIn(ZoneType.Battlefield).stream().filter(c -> c.isTapped()
                        && List.of("Plains", "Mountain").contains(c.getName()))),
                names(owner.getCardsIn(ZoneType.Library).stream()),
                names(owner.getCardsIn(ZoneType.Graveyard).stream()),
                names(owner.getCardsIn(ZoneType.Exile).stream()));
    }

    private static void cast(Player player, Card card, Consumer<SpellAbility> choice) {
        SpellAbility spell = card.getFirstSpellAbility();
        spell.setActivatingPlayer(player);
        if (!((PlayerControllerAi) player.getController()).playWithRollback(spell, choice)) {
            throw new AssertionError("Could not cast " + spell);
        }
    }

    private static void resolve(Game game) {
        game.getStack().resolveStack();
        finish(game);
    }

    private static void finish(Game game) {
        game.getAction().checkStateEffects(true);
        game.getStack().addAllTriggeredAbilitiesToStack();
    }

    private void run(String mode) {
        Game game = initAndCreateGame();
        Player owner = game.getPlayers().get(1), defender = game.getPlayers().get(0);
        owner.setTeam(1);
        defender.setTeam(0);
        game.getPhaseHandler().devModeSet(PhaseType.MAIN1, owner);
        boolean combatMode = mode.equals("combat");
        if (combatMode) {
            owner.dangerouslySetController(new PlayerControllerAi(game, owner, owner.getLobbyPlayer()) {
                @Override
                public boolean confirmAction(SpellAbility ability, PlayerActionConfirmMode mode,
                        String message, List<String> options, Card shown, Map<String, Object> params) {
                    if (ability.hasParam("CastTransformed")) {
                        return false;
                    }
                    return super.confirmAction(ability, mode, message, options, shown, params);
                }
            });
            addCard("Doubling Season", owner);
        }
        addCards("Forest", 4, owner);
        addCard("Island", defender);
        addCard("Mountain", defender);
        for (String land : List.of("Breeding Pool", "Plains", "Mountain")) {
            addCardToZone(land, owner, ZoneType.Library);
        }

        cast(owner, addCardToZone(FRONT, owner, ZoneType.Hand), ability -> {});
        resolve(game);
        trace(game, owner, defender, mode, "entry");
        Card battle = owner.getCardsIn(ZoneType.Battlefield).stream()
                .filter(card -> card.getName().equals(FRONT)).findFirst().orElseThrow();
        resolve(game);
        if (combatMode) {
            game.getPhaseHandler().devModeSet(PhaseType.COMBAT_DECLARE_BLOCKERS, owner);
            Combat combat = new Combat(owner);
            game.getPhaseHandler().setCombat(combat);
            for (String name : List.of("Hill Giant", "Grizzly Bears")) {
                Card attacker = addCard(name, owner);
                combat.addAttacker(attacker, battle);
                combat.setBlocked(attacker, false);
            }
            combat.assignCombatDamage(false);
            combat.dealAssignedDamage();
            finish(game);
            trace(game, owner, defender, mode, "damage");
            battle.subtractCounter(CounterEnumType.DEFENSE, 1, owner);
            finish(game);
            trace(game, owner, defender, mode, "defeated");
            resolve(game);
            trace(game, owner, defender, mode, "declined");
            return;
        }
        trace(game, owner, defender, mode, "searched");
        cast(defender, addCardToZone("Lightning Bolt", defender, ZoneType.Hand),
                ability -> ability.getTargets().add(battle));
        resolve(game);
        trace(game, owner, defender, mode, "defeated");
        if (mode.equals("countered")) {
            SpellAbility trigger = game.getStack().peekAbility();
            cast(defender, addCardToZone("Stifle", defender, ZoneType.Hand),
                    ability -> ability.getTargets().add(trigger));
            resolve(game);
            trace(game, owner, defender, mode, "countered");
        } else {
            resolve(game);
            trace(game, owner, defender, mode, "back-spell");
            resolve(game);
            trace(game, owner, defender, mode, "back-permanent");
        }
    }

    public static void main(String[] args) {
        try {
            SiegeTrace trace = new SiegeTrace();
            trace.initializeModel();
            trace.run("cast");
            trace.run("countered");
            trace.run("combat");
        } catch (Throwable error) {
            error.printStackTrace();
            System.exit(1);
        }
        System.exit(0);
    }
}
