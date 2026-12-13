package forge.ai.simulation;

import forge.ai.ComputerUtil;
import forge.ai.PlayerControllerAi;
import forge.game.Game;
import forge.game.ability.ApiType;
import forge.game.card.Card;
import forge.game.card.CounterEnumType;
import forge.game.phase.PhaseType;
import forge.game.player.Player;
import forge.game.spellability.SpellAbility;
import forge.game.zone.ZoneType;

public final class StormSagaTrace extends SimulationTest {
    private static final String SAGA = "Urza's Saga";
    private static final String WISHCLAW = "Wishclaw Talisman";

    private Game fixture(String... permanents) {
        Game game = initAndCreateGame();
        Player player = game.getPlayers().getFirst();
        player.setTeam(0);
        game.getPlayers().getLast().setTeam(1);
        for (String card : permanents) addCard(card, player);
        game.getPhaseHandler().devModeSet(PhaseType.MAIN1, player, 1);
        finish(game);
        return game;
    }

    private static Card find(Player seat, ZoneType zone, String name) {
        return seat.getCardsIn(zone).stream().filter(card -> card.getName().equals(name)).findFirst().orElseThrow();
    }

    private static void finish(Game game) {
        game.getAction().checkStateEffects(true);
        game.getStack().addAllTriggeredAbilitiesToStack();
    }

    private static void resolve(Game game) {
        if (game.getStack().isEmpty()) throw new AssertionError("expected a stack object");
        game.getStack().resolveStack();
        finish(game);
    }

    private static void play(Game game, Player player, SpellAbility ability) {
        ability.setActivatingPlayer(player);
        game.getPhaseHandler().setPriority(player);
        if (!((PlayerControllerAi) player.getController()).playWithRollback(ability, ignored -> {})) {
            throw new AssertionError("could not play " + ability);
        }
        finish(game);
    }

    private static void nextChapter(Game game, Player player, int turn) {
        player.getManaPool().clearPool(false);
        player.getCardsIn(ZoneType.Battlefield).forEach(card -> card.setTapped(false));
        game.getPhaseHandler().devModeSet(PhaseType.DRAW, player, turn);
        if (!game.getPhaseHandler().devAdvanceToPhase(PhaseType.MAIN1)) {
            throw new AssertionError("could not advance to the next chapter");
        }
        finish(game);
    }

    private void saga() {
        Game game = fixture("Mountain", "Mountain", "Ornithopter");
        Player player = game.getPlayers().getFirst();
        for (String name : new String[]{"Sol Ring", "Walking Ballista", "Darksteel Citadel", "Mountain"}) {
            addCardToZone(name, player, ZoneType.Library);
        }
        Card land = player.playLand(addCardToZone(SAGA, player, ZoneType.Hand), null);
        finish(game);
        if (!land.getManaAbilities().isEmpty()) throw new AssertionError("mana before chapter one");
        resolve(game);
        SpellAbility mana = land.getManaAbilities().getFirst();
        mana.setActivatingPlayer(player);
        if (!ComputerUtil.playNoStack(player, mana, game, false)) throw new AssertionError("could not produce mana");
        System.out.printf("TRACE storm-saga|chapter-one|mana|%d%n", player.getManaPool().totalMana());

        nextChapter(game, player, 2);
        resolve(game);
        SpellAbility construct = land.getSpellAbilities().stream().filter(sa -> sa.getApi() == ApiType.Token).findFirst().orElseThrow();
        play(game, player, construct);
        resolve(game);
        var token = player.getCardsIn(ZoneType.Battlefield).stream().filter(Card::isToken).findFirst().orElseThrow();
        System.out.printf("TRACE storm-saga|chapter-two|construct|%d%n", token.getNetPower());

        nextChapter(game, player, 3);
        play(game, player, construct);
        resolve(game);
        resolve(game);
        var field = player.getCardsIn(ZoneType.Battlefield);
        var tokens = field.stream().filter(Card::isToken).toList();
        System.out.printf("TRACE storm-saga|chapter-three|ring|%b|saga-sacrificed|%b|constructs|%d|power|%d%n",
                field.stream().anyMatch(card -> card.getName().equals("Sol Ring")),
                player.getCardsIn(ZoneType.Graveyard).stream().anyMatch(card -> card.getName().equals(SAGA)),
                tokens.size(), tokens.getFirst().getNetPower());
    }

    private Card castWishclaw(Game game) {
        Player player = game.getPlayers().getFirst();
        addCardToZone("Sol Ring", player, ZoneType.Library);
        play(game, player, addCardToZone(WISHCLAW, player, ZoneType.Hand).getFirstSpellAbility());
        resolve(game);
        return find(player, ZoneType.Battlefield, WISHCLAW);
    }

    private static void activateWishclaw(Game game, Card artifact) {
        play(game, game.getPlayers().getFirst(), artifact.getSpellAbilities().stream()
                .filter(sa -> sa.getApi() == ApiType.ChangeZone).findFirst().orElseThrow());
    }

    private void wishclaw() {
        Game game = fixture("Swamp", "Swamp", "Swamp");
        Card artifact = castWishclaw(game);
        System.out.printf("TRACE storm-saga|wish|entry|%d%n", artifact.getCounters(CounterEnumType.WISH));
        activateWishclaw(game, artifact);
        System.out.printf("TRACE storm-saga|wish|announced|%d%n", artifact.getCounters(CounterEnumType.WISH));
        resolve(game);
        Player actor = game.getPlayers().getFirst(), receiver = game.getPlayers().getLast();
        System.out.printf("TRACE storm-saga|wish|resolved|%s|opponent-wishes|%d%n", actor.getCardsIn(ZoneType.Hand).getFirst().getName(),
                find(receiver, ZoneType.Battlefield, WISHCLAW).getCounters(CounterEnumType.WISH));
    }

    public static void main(String[] args) {
        try {
            var trace = new StormSagaTrace();
            trace.initializeModel();
            trace.saga();
            trace.wishclaw();
        } catch (Throwable problem) {
            problem.printStackTrace();
            System.exit(1);
        }
    }
}
