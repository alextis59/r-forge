package forge.ai.simulation;

import forge.StaticData;
import forge.ai.PlayerControllerAi;
import forge.game.Game;
import forge.game.GameEntity;
import forge.game.ability.AbilityKey;
import forge.game.ability.AbilityUtils;
import forge.game.ability.effects.CharmEffect;
import forge.game.ability.effects.RollDiceEffect;
import forge.game.card.Card;
import forge.game.card.sticker.Sticker;
import forge.game.phase.PhaseType;
import forge.game.player.DelayedReveal;
import forge.game.player.Player;
import forge.game.spellability.SpellAbility;
import forge.game.zone.ZoneType;
import forge.util.MyRandom;
import forge.util.collect.FCollectionView;

import java.util.ArrayList;
import java.util.List;
import java.util.Map;
import java.util.Random;

/** Observations from the Forge rules and pinned functional printings. */
public final class AttractionTrace extends SimulationTest {
    private Game prepare(PhaseType phase) {
        var game = initAndCreateGame();
        game.getPlayers().get(0).setTeam(0);
        var player = game.getPlayers().get(1);
        player.setTeam(1);
        game.getPhaseHandler().devModeSet(phase, player);
        return game;
    }

    private static void finish(Game game) {
        game.getAction().checkStateEffects(true);
        game.getStack().addAllTriggeredAbilitiesToStack();
    }

    private Card attraction(Player player, String name, String collector, ZoneType zone) {
        var paper = StaticData.instance().getVariantCards().getCard(name, "UNF", collector);
        if (paper == null) throw new AssertionError("Missing printing " + collector);
        var card = Card.fromPaperCard(paper, player);
        if (card.getAttractionLights().isEmpty()) {
            throw new AssertionError("No lights on " + paper + ", variant " + paper.getFunctionalVariant());
        }
        card.setCollectible(true);
        player.getZone(zone).add(card);
        return card;
    }

    private static void nextRoll(int face) {
        long seed = 0;
        while (new Random(seed).nextInt(6) + 1 != face) seed++;
        MyRandom.setRandom(new Random(seed));
    }

    private void commandPerformance() {
        var game = prepare(PhaseType.MAIN1);
        var player = game.getPlayers().get(1);
        attraction(player, "Information Booth", "218a", ZoneType.AttractionDeck);
        attraction(player, "Concession Stand", "205b", ZoneType.AttractionDeck);
        addCardToZone("Forest", player, ZoneType.Library);
        var command = addCardToZone("Command Performance", player, ZoneType.Hand).getFirstSpellAbility();
        command.setActivatingPlayer(player);
        var modes = CharmEffect.makePossibleOptions(command);
        CharmEffect.chainAbilities(command, new ArrayList<>(List.of(modes.get(1), modes.get(0))));
        nextRoll(2);
        AbilityUtils.resolve(command);
        finish(game);
        int triggered = game.getStack().size();
        if (triggered != 1) {
            throw new AssertionError("Command Performance dice " + player.getDiceRollsThisTurn()
                    + ", visits " + player.getAttractionsVisitedThisTurn());
        }
        while (!game.getStack().isEmpty()) game.getStack().resolveStack();
        long draws = player.getCardsIn(ZoneType.Hand).stream().filter(c -> c.getName().equals("Forest")).count();
        System.out.printf("TRACE attraction|command-open-roll|%d|%d|%d%n",
                player.getCardsIn(ZoneType.AttractionDeck).size(), triggered, draws);
    }

    private void precombat() {
        var game = prepare(PhaseType.DRAW);
        var player = game.getPlayers().get(1);
        var shop = attraction(player, "Costume Shop", "206a", ZoneType.Battlefield);
        var stand = attraction(player, "Concession Stand", "205b", ZoneType.Battlefield);
        attraction(game.getPlayers().get(0), "Information Booth", "218a", ZoneType.Battlefield);
        var bear = addCard("Grizzly Bears", player);
        var sheet = StaticData.instance().getVariantCards().getCard("Ancestral Hot Dog Minotaur");
        player.getZone(ZoneType.StickerSheets).add(Card.fromPaperCard(sheet, player));
        finish(game);
        nextRoll(2);
        if (!game.getPhaseHandler().devAdvanceToPhase(PhaseType.MAIN1, () -> finish(game))) {
            throw new AssertionError("Could not reach precombat main phase");
        }
        finish(game);
        if (game.getStack().size() != 1) {
            throw new AssertionError("Precombat dice " + player.getDiceRollsThisTurn() + ", shop lights "
                    + shop.getAttractionLights() + ", stand lights " + stand.getAttractionLights()
                    + ", visits " + player.getAttractionsVisitedThisTurn());
        }
        System.out.printf("TRACE attraction|light-match|%d%n", game.getStack().size());
        game.getAction().moveToHand(shop, null);
        finish(game);
        player.runWithController(() -> {
            while (!game.getStack().isEmpty()) game.getStack().resolveStack();
        }, new PlayerControllerAi(game, player, player.getLobbyPlayer()) {
            @Override
            public Sticker chooseSticker(List<Sticker> options, Card target, SpellAbility ability, boolean optional) {
                return options.stream().filter(s -> s.getSlot().equals("STK1")).findFirst().orElseThrow();
            }

            @Override
            public <T extends GameEntity> T chooseSingleEntityForEffect(FCollectionView<T> options, DelayedReveal reveal,
                    SpellAbility ability, String title, boolean optional, Player target, Map<String, Object> params) {
                return options.stream().filter(bear::equals).findFirst().orElseThrow();
            }
        });
        game.getAction().exile(stand, null, AbilityKey.newMap());
        System.out.printf("TRACE attraction|departure|%d|%d|%d|%d|%d%n",
                player.getCardsIn(ZoneType.Junkyard).size(), player.getCardsIn(ZoneType.Graveyard).size(),
                player.getCardsIn(ZoneType.Hand).size(), bear.getStickers().size(), player.getCardsIn(ZoneType.Exile).size());
    }

    private void opening() {
        var game = prepare(PhaseType.MAIN1);
        var player = game.getPlayers().get(1);
        attraction(player, "Costume Shop", "206a", ZoneType.AttractionDeck);
        attraction(player, "Fortune Teller", "212a", ZoneType.AttractionDeck);
        var attendant = addCardToZone("Deadbeat Attendant", player, ZoneType.Hand);
        game.getAction().moveToPlay(attendant, null, AbilityKey.newMap());
        finish(game);
        game.getStack().resolveStack();
        int first = player.getCardsIn(ZoneType.Battlefield).size() - 1;
        var step = addCardToZone("Step Right Up", player, ZoneType.Hand).getFirstSpellAbility();
        step.setActivatingPlayer(player);
        AbilityUtils.resolve(step);
        int second = player.getCardsIn(ZoneType.Battlefield).size() - 1;
        AbilityUtils.resolve(step);
        int third = player.getCardsIn(ZoneType.Battlefield).size() - 1;
        System.out.printf("TRACE attraction|opening|%d|%d|%d%n", first, second, third);
    }

    private void ordinaryRoll() {
        var game = prepare(PhaseType.MAIN1);
        var player = game.getPlayers().get(1);
        attraction(player, "Information Booth", "218a", ZoneType.Battlefield);
        finish(game);
        nextRoll(2);
        int result = RollDiceEffect.rollDiceForPlayer(null, player, 1, 6);
        if (result != 2) throw new AssertionError("Expected an ordinary roll of 2");
        finish(game);
        System.out.printf("TRACE attraction|ordinary-roll|%d|%d%n",
                game.getStack().size(), player.getCardsIn(ZoneType.Hand).size());
    }

    public static void main(String[] args) {
        try {
            var trace = new AttractionTrace();
            trace.initializeModel();
            trace.commandPerformance();
            trace.precombat();
            trace.opening();
            trace.ordinaryRoll();
        } catch (Exception e) {
            throw new IllegalStateException(e);
        }
    }
}
