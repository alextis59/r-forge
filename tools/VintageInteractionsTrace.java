package forge.ai.simulation;

import forge.ai.AiCostDecision;
import forge.ai.PlayerControllerAi;
import forge.game.Game;
import forge.game.GameObject;
import forge.game.ability.ApiType;
import forge.game.card.Card;
import forge.game.card.CounterEnumType;
import forge.game.combat.Combat;
import forge.game.cost.CostPayment;
import forge.game.cost.CostSacrifice;
import forge.game.cost.PaymentDecision;
import forge.game.phase.PhaseType;
import forge.game.player.Player;
import forge.game.spellability.SpellAbility;
import forge.game.zone.ZoneType;
import java.util.List;
import java.util.Map;

public final class VintageInteractionsTrace extends SimulationTest {
    private Game fixture() {
        Game game = initAndCreateGame();
        Player one = game.getPlayers().getFirst(), two = game.getPlayers().getLast();
        one.setTeam(0);
        two.setTeam(1);
        game.getPhaseHandler().devModeSet(PhaseType.MAIN1, one, 1);
        for (Player p : game.getPlayers()) {
            p.setLife(20, null);
            for (int i = 0; i < 8; i++) addCardToZone("Island", p, ZoneType.Library);
        }
        return game;
    }

    private static void finish(Game game) {
        game.getAction().checkStateEffects(true);
        while (game.getStack().addAllTriggeredAbilitiesToStack()) { }
    }

    private static void resolve(Game game) {
        finish(game);
        while (!game.getStack().isEmpty()) {
            game.getStack().resolveStack();
            finish(game);
        }
    }

    private static void announce(Player player, SpellAbility ability, GameObject target) {
        ability.setActivatingPlayer(player);
        if (!((PlayerControllerAi) player.getController()).playWithRollback(ability, cast -> {
            cast.resetTargets();
            if (target != null) cast.getTargets().add(target);
        })) throw new AssertionError("Could not announce " + ability);
        finish(player.getGame());
    }

    private SpellAbility hand(Player player, String name) {
        return addCardToZone(name, player, ZoneType.Hand).getFirstSpellAbility();
    }

    private static void attack(Player actor, Player other, Card attacker) {
        Game game = actor.getGame();
        attacker.setSickness(false);
        actor.runWithController(() -> {
            if (!game.getPhaseHandler().devAdvanceToPhase(
                    PhaseType.COMBAT_DECLARE_ATTACKERS, () -> finish(game))) {
                throw new AssertionError("Could not declare attackers");
            }
        }, new PlayerControllerAi(game, actor, actor.getLobbyPlayer()) {
            @Override
            public void declareAttackers(Player who, Combat combat) {
                combat.addAttacker(attacker, other);
            }
        });
        finish(game);
    }

    private static SpellAbility boast(Card attacker) {
        return attacker.getSpellAbilities().stream().filter(a -> a.getApi() == ApiType.DealDamage)
                .findFirst().orElseThrow();
    }

    private static void sacrifice(Player actor, SpellAbility ability, Card fodder, GameObject target) {
        ability.setActivatingPlayer(actor);
        ability.resetTargets();
        if (!ability.canTarget(target) || !ability.canPlay() || !ability.checkRestrictions(actor)) {
            throw new AssertionError("Unavailable Boast ability");
        }
        ability.getTargets().add(target);
        ability.resetPaidHash();
        Game game = actor.getGame();
        game.getStack().freezeStack(ability);
        var decision = new AiCostDecision(actor, ability, false) {
            @Override
            public PaymentDecision visit(CostSacrifice cost) {
                if (!fodder.isInPlay() || fodder.getController() != actor || fodder == ability.getHostCard()
                        || !(fodder.isCreature() || fodder.isArtifact())) {
                    throw new AssertionError("Illegal sacrifice " + fodder);
                }
                return PaymentDecision.card(fodder);
            }
        };
        if (!new CostPayment(ability.getPayCosts(), ability).payComputerCosts(decision)) {
            throw new AssertionError("Could not sacrifice " + fodder);
        }
        game.getStack().addAndUnfreeze(ability);
        finish(game);
    }

    private void bombardiers(String mode) {
        Game game = fixture();
        Player one = game.getPlayers().getFirst(), two = game.getPlayers().getLast();
        Card host = addCard("Broadside Bombardiers", one);
        if (mode.equals("birgi")) {
            addCard("Birgi, God of Storytelling", one);
            Card artifact = addCard("Mind Stone", one);
            Card creature = addCard("Hill Giant", one);
            Card bear = addCard("Grizzly Bears", two);
            attack(one, two, host);
            sacrifice(one, boast(host), artifact, bear);
            resolve(game);
            sacrifice(one, boast(host), creature, two);
            resolve(game);
            System.out.printf("TRACE vintage-interactions|boast-birgi|%d|%d%n",
                    two.getLife(), two.getCardsIn(ZoneType.Graveyard).size());
        } else {
            Card fodder = addCard(mode.equals("artifact") ? "Mind Stone" : "Hill Giant", one);
            attack(one, two, host);
            sacrifice(one, boast(host), fodder, two);
            game.getAction().moveToHand(host, null);
            resolve(game);
            System.out.printf("TRACE vintage-interactions|boast-%s|%d|%d%n",
                    mode, two.getLife(), one.getCardsIn(ZoneType.Graveyard).size());
        }
    }

    private void mai(boolean storm) {
        Game game = fixture();
        Player one = game.getPlayers().getFirst(), two = game.getPlayers().getLast();
        Card mai = addCard("Mai, Scornful Striker", one);
        if (storm) {
            addCard("Forest", one);
            addCard("Island", one);
            addCard("Mountain", one);
            addCard("Mountain", one);
            announce(one, hand(one, "Grizzly Bears"), null);
            resolve(game);
            announce(one, hand(one, "Grapeshot"), two);
        } else {
            addCard("Island", one);
            addCard("Island", two);
            addCard("Island", two);
            SpellAbility opt = hand(one, "Opt");
            announce(one, opt, null);
            announce(two, hand(two, "Counterspell"), opt);
            game.getAction().moveToHand(mai, null);
        }
        resolve(game);
        System.out.printf("TRACE vintage-interactions|mai-%s|%d|%d%n",
                storm ? "storm" : "countered", one.getLife(), two.getLife());
    }

    private void shredder(boolean simultaneous) {
        Game game = fixture();
        Player one = game.getPlayers().getFirst(), two = game.getPlayers().getLast();
        Card shredder = addCard("Super Shredder", one);
        if (simultaneous) {
            addCard("Hill Giant", one);
            addCard("Grizzly Bears", two);
            for (int i = 0; i < 4; i++) addCard("Plains", one);
            announce(one, hand(one, "Wrath of God"), null);
            game.getStack().resolveStack();
            finish(game);
            System.out.printf("TRACE vintage-interactions|shredder-simultaneous|%d%n", game.getStack().size());
        } else {
            Card island = addCard("Island", one);
            Card bear = addCard("Grizzly Bears", two);
            addCard("Mind Stone", two);
            addCard("Sol Ring", two);
            for (int i = 0; i < 4; i++) addCard("Mountain", one);
            finish(game);
            game.getAction().moveToHand(island, null);
            game.getAction().exile(bear, null, Map.of());
            resolve(game);
            announce(one, hand(one, "Shatterstorm"), null);
            resolve(game);
            System.out.printf("TRACE vintage-interactions|shredder-departures|%d|%d%n",
                    shredder.getCounters(CounterEnumType.P1P1), two.getCardsIn(ZoneType.Graveyard).size());
        }
    }

    public static void main(String[] args) {
        try {
            VintageInteractionsTrace trace = new VintageInteractionsTrace();
            trace.initializeModel();
            for (String mode : List.of("artifact", "creature", "birgi")) trace.bombardiers(mode);
            trace.mai(false);
            trace.mai(true);
            trace.shredder(false);
            trace.shredder(true);
            System.exit(0);
        } catch (Throwable error) {
            error.printStackTrace();
            System.exit(1);
        }
    }
}
