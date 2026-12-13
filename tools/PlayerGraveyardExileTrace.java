package forge.ai.simulation;

import forge.ai.AiCostDecision;
import forge.ai.ComputerUtil;
import forge.ai.ComputerUtilCost;
import forge.ai.PlayerControllerAi;
import forge.game.Game;
import forge.game.GameEntity;
import forge.game.GameStage;
import forge.game.ability.AbilityKey;
import forge.game.ability.ApiType;
import forge.game.card.Card;
import forge.game.cost.Cost;
import forge.game.cost.CostPayment;
import forge.game.phase.PhaseType;
import forge.game.player.Player;
import forge.game.spellability.SpellAbility;
import forge.game.zone.ZoneType;
import forge.util.collect.FCollectionView;

import java.util.List;

/** Execute the printed targeted graveyard effects against the pinned Java release. */
public final class PlayerGraveyardExileTrace extends SimulationTest {
    private Game fixture() {
        Game game = initAndCreateGame();
        Player actor = game.getPlayers().getFirst(), other = game.getPlayers().getLast();
        actor.setTeam(0);
        other.setTeam(1);
        actor.setLife(20, null);
        other.setLife(20, null);
        game.setStartingPlayer(actor);
        game.setAge(GameStage.Play);
        game.getPhaseHandler().devModeSet(PhaseType.MAIN1, actor, 1);
        return game;
    }

    private static void finish(Game game) {
        game.getAction().checkStateEffects(true);
        game.getStack().addAllTriggeredAbilitiesToStack();
    }

    private static void resolve(Game game) {
        while (!game.getStack().isEmpty()) {
            game.getStack().resolveStack();
            finish(game);
        }
    }

    private Card enter(Player player, String name) {
        Game game = player.getGame();
        Card host = game.getAction().moveToPlay(addCardToZone(name, player, ZoneType.Hand), null, AbilityKey.newMap());
        finish(game);
        return host;
    }

    private static void play(Player player, SpellAbility ability, GameEntity target) {
        Game game = player.getGame();
        ability.setActivatingPlayer(player);
        game.getPhaseHandler().setPriority(player);
        if (!((PlayerControllerAi) player.getController()).playWithRollback(ability, action -> {
            if (target != null) {
                action.resetTargets();
                action.getTargets().add(target);
            }
        })) throw new AssertionError("Could not play " + ability);
        finish(game);
    }

    private static void chooseGraveyard(Player controller, Player target, Runnable action) {
        Game game = controller.getGame();
        controller.runWithController(action, new PlayerControllerAi(game, controller, controller.getLobbyPlayer()) {
            @Override
            public void orderAndPlaySimultaneousSa(List<SpellAbility> abilities) {
                for (SpellAbility ability : abilities) {
                    if (ability.getApi() == ApiType.ChangeZoneAll && ability.usesTargeting()) {
                        ability.setActivatingPlayer(controller);
                        ability.resetTargets();
                        if (!ability.canTarget(target)) throw new AssertionError("Illegal player target " + target);
                        ability.getTargets().add(target);
                        if (!ComputerUtil.playStack(ability, controller, game)) throw new AssertionError("Missing exile trigger");
                    } else {
                        super.orderAndPlaySimultaneousSa(List.of(ability));
                    }
                }
            }
        });
    }

    private static String exiled(Player player) {
        return String.join(",", player.getCardsIn(ZoneType.Exile).stream().map(Card::getName).sorted().toList());
    }

    private void bog() {
        Game game = fixture();
        Player actor = game.getPlayers().getFirst(), other = game.getPlayers().getLast();
        addCardToZone("Island", actor, ZoneType.Graveyard);
        addCardToZone("Forest", other, ZoneType.Graveyard);
        addCardToZone("Grizzly Bears", other, ZoneType.Graveyard);
        Card inHand = addCardToZone("Bojuka Bog", actor, ZoneType.Hand);
        chooseGraveyard(actor, other, () -> {
            actor.playLand(inHand, null);
            finish(game);
        });
        Card bog = game.findById(inHand.getId());
        if (!bog.isTapped() || game.getStack().size() != 1) throw new AssertionError("Invalid Bojuka Bog entry");
        game.getAction().moveToHand(bog, null);
        addCardToZone("Lightning Bolt", other, ZoneType.Graveyard);
        resolve(game);
        System.out.printf("TRACE graveyard-exile|bog|%d|%s|%d%n", actor.getCardsIn(ZoneType.Graveyard).size(),
                exiled(other), actor.getCardsIn(ZoneType.Hand).size());
    }

    private void trawler() {
        Game game = fixture();
        Player actor = game.getPlayers().getFirst(), other = game.getPlayers().getLast();
        addCardToZone("Grizzly Bears", other, ZoneType.Graveyard);
        addCards("Swamp", 3, actor);
        play(actor, addCardToZone("Boggart Trawler", actor, ZoneType.Hand).getFirstSpellAbility(), null);
        chooseGraveyard(actor, other, () -> resolve(game));
        System.out.printf("TRACE graveyard-exile|trawler|%s%n", exiled(other));
    }

    private void modalLand(boolean pay) {
        Game game = fixture();
        Player actor = game.getPlayers().getFirst(), other = game.getPlayers().getLast();
        addCardToZone("Grizzly Bears", other, ZoneType.Graveyard);
        actor.dangerouslySetController(new PlayerControllerAi(game, actor, actor.getLobbyPlayer()) {
            @Override
            public boolean payCostToPreventEffect(Cost cost, SpellAbility ability, boolean alreadyPaid,
                    FCollectionView<Player> payers) {
                return pay && ComputerUtilCost.canPayCost(cost, ability, actor, true)
                        && new CostPayment(cost, ability).payComputerCosts(new AiCostDecision(actor, ability, true));
            }
        });
        Card inHand = addCardToZone("Boggart Trawler", actor, ZoneType.Hand);
        SpellAbility play = inHand.getAllPossibleAbilities(actor, false).stream().filter(SpellAbility::isLandAbility)
                .findFirst().orElseThrow();
        play.setActivatingPlayer(actor);
        if (!play.canPlay()) throw new AssertionError("Invalid Boggart Bog play");
        play.resolve();
        finish(game);
        Card bog = game.findById(inHand.getId());
        if (!bog.getName().equals("Boggart Bog")) throw new AssertionError("Unexpected face " + bog);
        System.out.printf("TRACE graveyard-exile|modal-land|%b|%d|%b|%d%n", pay, actor.getLife(), bog.isTapped(), game.getStack().size());
    }

    private void protection() {
        Game game = fixture();
        Player actor = game.getPlayers().getFirst(), other = game.getPlayers().getLast();
        addCardToZone("Grizzly Bears", other, ZoneType.Graveyard);
        addCards("Plains", 3, other);
        chooseGraveyard(actor, other, () -> enter(actor, "Angel of Finality"));
        play(other, addCardToZone("Teferi's Protection", other, ZoneType.Hand).getFirstSpellAbility(), null);
        resolve(game);
        System.out.printf("TRACE graveyard-exile|protected|%d|%s%n", other.getCardsIn(ZoneType.Graveyard).size(), exiled(other));
    }

    private void crypt() {
        Game game = fixture();
        Player actor = game.getPlayers().getFirst(), other = game.getPlayers().getLast();
        addCardToZone("Island", actor, ZoneType.Graveyard);
        addCardToZone("Forest", other, ZoneType.Graveyard);
        Card crypt = enter(actor, "Tormod's Crypt");
        SpellAbility activation = crypt.getSpellAbilities().stream().filter(a -> a.getApi() == ApiType.ChangeZoneAll)
                .findFirst().orElseThrow();
        play(actor, activation, actor);
        int before = actor.getCardsIn(ZoneType.Graveyard).size();
        resolve(game);
        System.out.printf("TRACE graveyard-exile|crypt|%d|%s|%d%n", before, exiled(actor), other.getCardsIn(ZoneType.Graveyard).size());
    }

    private void incursion() {
        Game game = fixture();
        Player actor = game.getPlayers().getFirst(), other = game.getPlayers().getLast();
        addCards("Swamp", 3, actor);
        addCardToZone("Forest", other, ZoneType.Graveyard);
        addCardToZone("Grizzly Bears", other, ZoneType.Graveyard);
        play(actor, addCardToZone("Crypt Incursion", actor, ZoneType.Hand).getFirstSpellAbility(), other);
        addCardToZone("Hill Giant", other, ZoneType.Graveyard);
        resolve(game);
        System.out.printf("TRACE graveyard-exile|incursion|%d|%s|%s%n", actor.getLife(), exiled(other),
                other.getCardsIn(ZoneType.Graveyard).getFirst().getName());
    }

    private void respond(String mode) {
        Game game = fixture();
        Player actor = game.getPlayers().getFirst(), other = game.getPlayers().getLast();
        SpellAbility response;
        if (mode.equals("crypt")) {
            response = enter(actor, "Tormod's Crypt").getSpellAbilities().stream()
                    .filter(a -> a.getApi() == ApiType.ChangeZoneAll).findFirst().orElseThrow();
        } else {
            addCards("Swamp", 3, actor);
            response = addCardToZone("Crypt Incursion", actor, ZoneType.Hand).getFirstSpellAbility();
        }
        addCards("Swamp", 4, other);
        Card giant = addCardToZone("Hill Giant", other, ZoneType.Graveyard);
        game.getPhaseHandler().devModeSet(PhaseType.MAIN1, other, 1);
        play(other, addCardToZone("Zombify", other, ZoneType.Hand).getFirstSpellAbility(), giant);
        play(actor, response, other);
        resolve(game);
        long nonlands = other.getCardsIn(ZoneType.Battlefield).stream().filter(c -> !c.isLand()).count();
        System.out.printf("TRACE graveyard-exile|response|%s|%d|%s|%d%n", mode, actor.getLife(), exiled(other), nonlands);
    }

    private void stone() {
        Game game = fixture();
        Player actor = game.getPlayers().getFirst(), other = game.getPlayers().getLast();
        addCards("Swamp", 2, actor);
        addCards("Mountain", 3, other);
        addCardToZone("Forest", actor, ZoneType.Library);
        Card giant = addCard("Hill Giant", actor), lion = addCard("Silvercoat Lion", actor);
        Card bears = addCard("Grizzly Bears", other), artifact = addCard("Mind Stone", other);
        Card stone = enter(actor, "Stone of Erech");
        for (Card card : List.of(giant, bears, artifact)) {
            game.getAction().moveToGraveyard(card, null);
            finish(game);
        }
        if (!exiled(other).equals("Grizzly Bears")) throw new AssertionError("Invalid death replacement");
        game.getPhaseHandler().devModeSet(PhaseType.MAIN1, other, 1);
        play(other, addCardToZone("Act of Treason", other, ZoneType.Hand).getFirstSpellAbility(), lion);
        resolve(game);
        game.getAction().moveToGraveyard(game.getCardState(lion), null);
        finish(game);
        SpellAbility activation = stone.getSpellAbilities().stream().filter(a -> a.getApi() == ApiType.ChangeZoneAll)
                .findFirst().orElseThrow();
        play(actor, activation, other);
        resolve(game);
        System.out.printf("TRACE graveyard-exile|stone|%s|%s|%s%n", exiled(actor), exiled(other),
                actor.getCardsIn(ZoneType.Hand).getFirst().getName());
    }

    public static void main(String[] args) {
        var trace = new PlayerGraveyardExileTrace();
        trace.initializeModel();
        trace.bog();
        trace.trawler();
        trace.modalLand(false);
        trace.modalLand(true);
        trace.protection();
        trace.crypt();
        trace.incursion();
        trace.respond("crypt");
        trace.respond("incursion");
        trace.stone();
    }
}
