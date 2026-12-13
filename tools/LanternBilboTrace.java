package forge.ai.simulation;

import forge.ai.ComputerUtil;
import forge.ai.PlayerControllerAi;
import forge.game.Game;
import forge.game.GameEntity;
import forge.game.ability.AbilityKey;
import forge.game.ability.ApiType;
import forge.game.card.Card;
import forge.game.combat.Combat;
import forge.game.combat.CombatUtil;
import forge.game.phase.PhaseType;
import forge.game.player.DelayedReveal;
import forge.game.player.Player;
import forge.game.player.PlayerActionConfirmMode;
import forge.game.spellability.SpellAbility;
import forge.game.trigger.WrappedAbility;
import forge.game.zone.ZoneType;
import forge.util.collect.FCollectionView;
import java.util.List;
import java.util.Map;
import java.util.function.Consumer;

public final class LanternBilboTrace extends SimulationTest {
    private Game fixture() {
        Game game = initAndCreateGame();
        Player one = game.getPlayers().getFirst(), two = game.getPlayers().getLast();
        one.setTeam(0);
        two.setTeam(1);
        game.getPhaseHandler().devModeSet(PhaseType.MAIN1, one, 1);
        for (Player player : game.getPlayers()) {
            player.setLife(20, null);
            for (int i = 0; i < 6; i++) addCardToZone("Island", player, ZoneType.Library);
        }
        return game;
    }

    private static void finish(Game game) {
        game.getAction().checkStateEffects(true);
        while (game.getStack().addAllTriggeredAbilitiesToStack()) { }
    }

    private static void resolve(Game game) {
        while (!game.getStack().isEmpty()) {
            game.getStack().resolveStack();
            finish(game);
        }
    }

    private static void announce(Player player, SpellAbility ability, Consumer<SpellAbility> targets) {
        ability.setActivatingPlayer(player);
        if (!((PlayerControllerAi) player.getController()).playWithRollback(ability, targets)) {
            throw new AssertionError("Could not announce " + ability);
        }
        finish(player.getGame());
    }

    private Card lantern(Player player, Card target) {
        Game game = player.getGame();
        Card host = addCardToZone("Soul-Guide Lantern", player, ZoneType.Hand);
        player.runWithController(() -> {
            game.getAction().moveToPlay(host, player, null, AbilityKey.newMap());
            finish(game);
            resolve(game);
        }, new PlayerControllerAi(game, player, player.getLobbyPlayer()) {
            @Override
            public void orderAndPlaySimultaneousSa(List<SpellAbility> abilities) {
                for (SpellAbility ability : abilities) {
                    if (!ability.canTarget(target)) throw new AssertionError("Illegal Lantern target");
                    ability.resetTargets();
                    ability.getTargets().add(target);
                    if (!ComputerUtil.playStack(ability, player, game)) {
                        throw new AssertionError("Could not announce Lantern's entry trigger");
                    }
                }
            }
        });
        return player.getCardsIn(ZoneType.Battlefield).stream()
                .filter(card -> card.getName().equals("Soul-Guide Lantern")).findFirst().orElseThrow();
    }

    private static SpellAbility activated(Card card, ApiType api) {
        return card.getSpellAbilities().stream().filter(a -> a.getApi() == api).findFirst().orElseThrow();
    }

    private void lantern(boolean draw) {
        Game game = fixture();
        Player one = game.getPlayers().getFirst(), two = game.getPlayers().getLast();
        if (draw) {
            addCard("Island", one);
            addCardToZone("Swamp", two, ZoneType.Graveyard);
            Card host = lantern(one, addCardToZone("Forest", one, ZoneType.Graveyard));
            announce(one, activated(host, ApiType.Draw), cast -> { });
            resolve(game);
            System.out.printf("TRACE lantern-bilbo|lantern-draw|%d|%d|%d%n",
                    one.getCardsIn(ZoneType.Hand).size(), one.getCardsIn(ZoneType.Exile).size(),
                    two.getCardsIn(ZoneType.Graveyard).size());
        } else {
            addCardToZone("Swamp", one, ZoneType.Graveyard);
            addCardToZone("Mountain", two, ZoneType.Graveyard);
            Card host = lantern(one, addCardToZone("Forest", two, ZoneType.Graveyard));
            announce(one, activated(host, ApiType.ChangeZoneAll), cast -> { });
            addCardToZone("Plains", two, ZoneType.Graveyard);
            resolve(game);
            System.out.printf("TRACE lantern-bilbo|lantern-purge|%d|%d|%d%n",
                    one.getCardsIn(ZoneType.Graveyard).size(), two.getCardsIn(ZoneType.Graveyard).size(),
                    two.getCardsIn(ZoneType.Exile).size());
        }
    }

    private void bilbo(String mode) {
        Game game = fixture();
        Player one = game.getPlayers().getFirst(), two = game.getPlayers().getLast();
        Card bilbo = addCard("Bilbo, Thief in the Night", one);
        bilbo.setSickness(false);
        boolean artifact = mode.equals("artifact");
        Card land = addCard(artifact ? "Island" : "Mountain", one);
        if (artifact) addCard("Island", one);
        addCard("Island", two);
        addCard("Island", two);
        String spellName = artifact ? "Mind Stone" : "Lightning Strike";
        addCardToZone(spellName, one, ZoneType.Graveyard);
        var picker = new PlayerControllerAi(game, one, one.getLobbyPlayer()) {
            @Override
            public boolean confirmTrigger(WrappedAbility ability) {
                return true;
            }

            @Override
            public boolean confirmAction(SpellAbility spell, PlayerActionConfirmMode mode,
                    String message, List<String> options, Card shown, Map<String, Object> params) {
                return true;
            }

            @Override
            public <T extends GameEntity> T chooseSingleEntityForEffect(FCollectionView<T> choices,
                    DelayedReveal reveal, SpellAbility spell, String prompt, boolean optional,
                    Player target, Map<String, Object> params) {
                return choices.isEmpty() ? null : choices.getFirst();
            }

            @Override
            public boolean playSaFromPlayEffect(SpellAbility spell) {
                return playWithRollback(spell, cast -> {
                    if (!artifact) {
                        cast.resetTargets();
                        cast.getTargets().add(two);
                    }
                });
            }
        };
        one.runWithController(() -> {
            game.getPhaseHandler().devModeSet(PhaseType.COMBAT_DECLARE_ATTACKERS, one);
            Combat combat = new Combat(one);
            game.getPhaseHandler().setCombat(combat);
            combat.addAttacker(bilbo, two);
            finish(game);
            CombatUtil.checkDeclaredAttacker(game, bilbo, combat, true);
            finish(game);
            if (artifact) game.getAction().moveToHand(bilbo, null);
            game.getStack().resolveStack();
            finish(game);
        }, picker);
        SpellAbility spell = game.getStack().peekAbility();
        if (spell == null || !spell.getHostCard().getName().equals(spellName)) {
            throw new AssertionError("Bilbo did not cast " + spellName);
        }
        if (mode.equals("countered") || mode.equals("returned")) {
            String answer = mode.equals("countered") ? "Counterspell" : "Remand";
            announce(two, addCardToZone(answer, two, ZoneType.Hand).getFirstSpellAbility(),
                    cast -> cast.getTargets().add(spell));
        }
        resolve(game);
        if (mode.equals("returned")) {
            System.out.printf("TRACE lantern-bilbo|bilbo-returned|%d|%d%n",
                    one.getCardsIn(ZoneType.Hand).size(), one.getCardsIn(ZoneType.Exile).size());
        } else if (artifact) {
            boolean present = one.getCardsIn(ZoneType.Battlefield).stream()
                    .anyMatch(card -> card.getName().equals(spellName));
            long tapped = one.getCardsIn(ZoneType.Battlefield).stream()
                    .filter(card -> card.isLand() && card.isTapped()).count();
            System.out.printf("TRACE lantern-bilbo|bilbo-artifact|%b|%d%n", present, tapped);
        } else {
            System.out.printf("TRACE lantern-bilbo|bilbo-%s|%d|%d|%b%n", mode,
                    two.getLife(), one.getCardsIn(ZoneType.Exile).size(), land.isTapped());
        }
    }

    public static void main(String[] args) {
        try {
            LanternBilboTrace trace = new LanternBilboTrace();
            trace.initializeModel();
            trace.lantern(false);
            trace.lantern(true);
            for (String mode : List.of("resolved", "countered", "returned", "artifact")) trace.bilbo(mode);
            System.exit(0);
        } catch (Throwable error) {
            error.printStackTrace();
            System.exit(1);
        }
    }
}
