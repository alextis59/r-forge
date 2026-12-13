package forge.ai.simulation;

import forge.ai.PlayerControllerAi;
import forge.game.Game;
import forge.game.GameActionUtil;
import forge.game.GameEntity;
import forge.game.card.Card;
import forge.game.card.CounterEnumType;
import forge.game.phase.PhaseType;
import forge.game.player.Player;
import forge.game.spellability.SpellAbility;
import forge.game.zone.ZoneType;
import java.util.List;
import java.util.function.Consumer;

public final class MurktideTrace extends SimulationTest {
    private static final String REGENT = "Murktide Regent";

    private Game fixture() {
        Game game = initAndCreateGame();
        game.getPhaseHandler().devModeSet(PhaseType.MAIN1, game.getPlayers().getFirst());
        return game;
    }

    private static void finish(Game game) {
        game.getAction().checkStateEffects(true);
        while (game.getStack().addAllTriggeredAbilitiesToStack()) {
            // Some announcements queue more triggers.
        }
    }

    private static void announce(Player player, SpellAbility ability, GameEntity target) {
        announceChoosing(player, ability, cast -> {
            if (target != null) cast.getTargets().add(target);
        });
    }

    private static void announceChoosing(Player player, SpellAbility ability, Consumer<SpellAbility> choice) {
        player.getGame().copyLastState();
        player.getGame().getTriggerHandler().resetActiveTriggers();
        ability.setActivatingPlayer(player);
        if (!((PlayerControllerAi) player.getController()).playWithRollback(ability, choice)) {
            throw new AssertionError("Unable to play " + ability);
        }
        finish(player.getGame());
    }

    private static void resolve(Game game) {
        game.getStack().resolveStack();
        finish(game);
    }

    private static void resolveAll(Game game) {
        while (!game.getStack().isEmpty()) resolve(game);
    }

    private static List<Card> regents(Player player) {
        return player.getCardsIn(ZoneType.Battlefield).stream().filter(card -> card.getName().equals(REGENT)).toList();
    }

    private static int counters(Card source) {
        return source.getCounters(CounterEnumType.P1P1);
    }

    private void announceRegent(Player player) {
        addCards("Island", 2, player);
        for (String card : List.of("Shock", "Ponder", "Grizzly Bears", "Opt", "Island")) {
            addCardToZone(card, player, ZoneType.Graveyard);
        }
        Card host = addCardToZone(REGENT, player, ZoneType.Hand);
        announce(player, host.getFirstSpellAbility(), null);
    }

    private void delve() {
        Game game = fixture();
        Player player = game.getPlayers().getFirst();
        addCard(REGENT, player);
        addCardToZone("Lightning Bolt", player, ZoneType.Exile);
        announceRegent(player);
        System.out.printf("TRACE murktide|delve-stack|%d|%d%n", game.getStack().size(), player.getCardsIn(ZoneType.Exile).size());
        resolveAll(game);
        List<Card> board = regents(player);
        System.out.printf("TRACE murktide|delve-resolved|%d|%d%n", counters(board.get(0)), counters(board.get(1)));

        Game replacement = fixture();
        Player caster = replacement.getPlayers().getFirst();
        addCard("Doubling Season", caster);
        announceRegent(caster);
        resolve(replacement);
        System.out.printf("TRACE murktide|entry-replacement|%d%n", counters(regents(caster).getFirst()));
    }

    private void moveCards() {
        Game game = fixture();
        Player player = game.getPlayers().getFirst();
        Player opponent = game.getPlayers().get(1);
        addCard(REGENT, player);
        Card crypt = addCard("Tormod's Crypt", player);
        for (String card : List.of("Shock", "Ponder", "Grizzly Bears", "Island")) {
            addCardToZone(card, player, ZoneType.Graveyard);
        }
        Card foreign = addCardToZone("Lightning Bolt", opponent, ZoneType.Graveyard);
        game.copyLastState();
        game.getTriggerHandler().resetActiveTriggers();
        game.getAction().exile(foreign, null, null);
        finish(game);
        if (!game.getStack().isEmpty()) throw new AssertionError("The opponent's graveyard did not match");
        SpellAbility cryptAbility = crypt.getSpellAbilities().stream().filter(SpellAbility::isActivatedAbility).findFirst().orElseThrow();
        announce(player, cryptAbility, player);
        resolve(game);
        System.out.printf("TRACE murktide|crypt-stack|%d|%d%n", game.getStack().size(), player.getCardsIn(ZoneType.Exile).size());
        resolveAll(game);
        Card hand = addCardToZone("Brainstorm", player, ZoneType.Graveyard);
        Card library = addCardToZone("Preordain", player, ZoneType.Graveyard);
        game.copyLastState();
        game.getAction().moveToHand(hand, null);
        finish(game);
        game.getAction().moveToLibrary(library, 0, null);
        finish(game);
        resolveAll(game);
        System.out.printf("TRACE murktide|other-zones|%d%n", counters(regents(player).getFirst()));
    }

    private void graveyardSpells() {
        Game game = fixture();
        Player player = game.getPlayers().getFirst();
        addCard(REGENT, player);
        addCards("Island", 4, player);
        addCards("Swamp", 3, player);
        for (String card : List.of("Forest", "Island", "Mountain", "Plains")) addCardToZone(card, player, ZoneType.Library);
        Card thinkTwice = addCardToZone("Think Twice", player, ZoneType.Graveyard);
        Card opt = addCardToZone("Opt", player, ZoneType.Graveyard);
        SpellAbility flashback = GameActionUtil.getAlternativeCosts(thinkTwice.getFirstSpellAbility(), player, false)
            .stream().filter(SpellAbility::isFlashback).findFirst().orElseThrow();
        announce(player, flashback, null);
        resolve(game);
        System.out.printf("TRACE murktide|flashback-trigger|%d|%d%n", game.getStack().size(), player.getCardsIn(ZoneType.Hand).size());
        resolve(game);
        Card will = addCardToZone("Yawgmoth's Will", player, ZoneType.Hand);
        announce(player, will.getFirstSpellAbility(), null);
        resolve(game);
        SpellAbility printed = GameActionUtil.getAlternativeCosts(opt.getFirstSpellAbility(), player, false)
            .stream().filter(SpellAbility::canPlay).findFirst().orElseThrow();
        announce(player, printed, null);
        resolve(game);
        System.out.printf("TRACE murktide|printed-trigger|%d|%d%n", game.getStack().size(), player.getCardsIn(ZoneType.Hand).size());
    }

    private void cloneAndBlink() {
        Game game = fixture();
        Player player = game.getPlayers().getFirst();
        announceRegent(player);
        resolve(game);
        Card original = regents(player).getFirst();
        addCards("Island", 4, player);
        Card clone = addCardToZone("Clone", player, ZoneType.Hand);
        announce(player, clone.getFirstSpellAbility(), null);
        resolve(game);
        List<Card> board = regents(player);
        System.out.printf("TRACE murktide|clone|%d|%d%n", counters(board.get(0)), counters(board.get(1)));
        Card brainstorm = addCardToZone("Brainstorm", player, ZoneType.Graveyard);
        game.copyLastState();
        game.getAction().exile(brainstorm, null, null);
        finish(game);
        if (game.getStack().size() != 2) throw new AssertionError("Expected a trigger from each Regent");
        addCard("Plains", player);
        Card blink = addCardToZone("Cloudshift", player, ZoneType.Hand);
        announce(player, blink.getFirstSpellAbility(), original);
        resolveAll(game);
        board = regents(player);
        System.out.printf("TRACE murktide|blink|%d|%d%n", counters(board.get(0)), counters(board.get(1)));
    }

    private void liveLinks() {
        Game game = fixture();
        Player player = game.getPlayers().getFirst();
        announceRegent(player);
        SpellAbility original = game.getStack().peekAbility();
        addCard("Island", player);
        addCard("Forest", player);
        Card doubleMajor = addCardToZone("Double Major", player, ZoneType.Hand);
        announceChoosing(player, doubleMajor.getFirstSpellAbility(), cast -> cast.getTargets().add(original));
        resolve(game);
        resolve(game);
        Card token = regents(player).getFirst();
        if (!token.isToken() || counters(token) != 0) throw new AssertionError("Spell copy inherited old delve links");
        Card opt = player.getCardsIn(ZoneType.Exile).stream().filter(card -> card.getName().equals("Opt")).findFirst().orElseThrow();
        Card inGraveyard = game.getAction().moveToGraveyard(opt, null);
        game.copyLastState();
        game.getAction().exile(inGraveyard, null, null);
        finish(game);
        resolve(game);
        if (counters(token) != 1) throw new AssertionError("Expected the Regent token to see Opt leave the graveyard");
        resolve(game);
        if (counters(regents(player).get(1)) != 2) throw new AssertionError("Returned exile visit counted as the original delve payment");
    }

    public static void main(String[] args) {
        try {
            MurktideTrace trace = new MurktideTrace();
            trace.initializeModel();
            trace.delve();
            trace.moveCards();
            trace.graveyardSpells();
            trace.cloneAndBlink();
            trace.liveLinks();
        } catch (Throwable problem) {
            problem.printStackTrace();
            System.exit(1);
        }
    }
}
