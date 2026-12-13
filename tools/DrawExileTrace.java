package forge.ai.simulation;

import forge.ai.PlayerControllerAi;
import forge.game.Game;
import forge.game.ability.AbilityKey;
import forge.game.ability.ApiType;
import forge.game.card.Card;
import forge.game.phase.PhaseType;
import forge.game.player.Player;
import forge.game.replacement.ReplacementEffect;
import forge.game.replacement.ReplacementType;
import forge.game.spellability.SpellAbility;
import forge.game.zone.ZoneType;
import java.util.List;
import java.util.function.Predicate;

public final class DrawExileTrace extends SimulationTest {
    private static final String ERUTH = "Eruth, Tormented Prophet";
    private static final String MASK = "Uba Mask";
    private static final String FATE = "Shared Fate";
    private static final String CONTRACT = "Asmodeus the Archfiend";

    private record Board(Game game, Player actor, Player other) {}

    private Board fixture(List<String> own, List<String> opposite, List<String> ownLibrary,
            List<String> otherLibrary) {
        Game game = initAndCreateGame();
        Player actor = game.getPlayers().get(0);
        Player other = game.getPlayers().get(1);
        actor.setTeam(0);
        other.setTeam(1);
        actor.setLife(20, null);
        other.setLife(20, null);
        for (String card : own) addCard(card, actor);
        for (String card : opposite) addCard(card, other);
        for (String card : ownLibrary) addCardToZone(card, actor, ZoneType.Library);
        for (String card : otherLibrary) addCardToZone(card, other, ZoneType.Library);
        game.getPhaseHandler().devModeSet(PhaseType.MAIN1, actor);
        finish(game);
        return new Board(game, actor, other);
    }

    private static void finish(Game game) {
        game.getAction().checkStateEffects(true);
        while (game.getStack().addAllTriggeredAbilitiesToStack()) {
            // Announcement can add more triggered abilities.
        }
    }

    private static void resolve(Game game) {
        if (game.getStack().isEmpty()) throw new AssertionError("empty stack");
        game.getStack().resolveStack();
        finish(game);
    }

    private static void draw(Player player, int count) {
        player.drawCards(count);
        finish(player.getGame());
    }

    private static void nextTurn(Board board) {
        board.game().getEndOfTurn().executeUntil();
        board.game().getCleanup().executeUntil();
        for (Player player : board.game().getPlayers()) player.onCleanupPhase();
        board.game().getPhaseHandler().devModeSet(PhaseType.UPKEEP, board.other(), 2);
        finish(board.game());
    }

    private static void chooseReplacement(Player player, Card source) {
        player.dangerouslySetController(new PlayerControllerAi(player.getGame(), player, player.getLobbyPlayer()) {
            @Override
            public ReplacementEffect chooseSingleReplacementEffect(List<ReplacementEffect> choices) {
                for (ReplacementEffect choice : choices) {
                    if (choice.getMode() == ReplacementType.Draw && choice.getHostCard().equals(source)) {
                        return choice;
                    }
                }
                return super.chooseSingleReplacementEffect(choices);
            }
        });
    }

    private static long visible(Player owner, Player viewer) {
        return owner.getCardsIn(ZoneType.Exile).stream()
                .filter(card -> !card.isFaceDown() || card.mayPlayerLook(viewer)).count();
    }

    private static String state(Player owner, Player other, boolean shared) {
        String ownerVisibility = shared ? "-" : Long.toString(visible(owner, owner));
        return owner.getLife() + "/" + owner.getCardsIn(ZoneType.Hand).size()
                + "/" + owner.getCardsIn(ZoneType.Library).size() + "/" + owner.getCardsIn(ZoneType.Exile).size()
                + "/" + ownerVisibility + "/" + visible(owner, other);
    }

    private static long permissions(Player player) {
        return player.getGame().getCardsIn(ZoneType.Exile).stream().filter(card -> !card.mayPlay(player).isEmpty()).count();
    }

    private static void checkpoint(Board board, String label, String stage) {
        if (board.game().isGameOver()) throw new AssertionError("unexpected game over in " + label);
        boolean shared = label.equals("shared");
        if (shared) {
            System.out.printf("Shared Fate Java owner visibility at %s: %d / %d%n",
                    stage, visible(board.actor(), board.actor()), visible(board.other(), board.other()));
        }
        System.out.printf("TRACE draw-exile|%s|%s|%s|%s|%d|%d%n", label, stage,
                state(board.actor(), board.other(), shared), state(board.other(), board.actor(), shared),
                permissions(board.actor()), permissions(board.other()));
    }

    private static SpellAbility grant(Player actor, Predicate<SpellAbility> kind) {
        SpellAbility ability = actor.getGame().getCardsIn(ZoneType.Exile).stream()
                .flatMap(card -> card.getAllPossibleAbilities(actor, false).stream())
                .filter(candidate -> candidate.getMayPlay() != null && kind.test(candidate))
                .findFirst().orElseThrow();
        ability.setActivatingPlayer(actor);
        return ability;
    }

    private static void play(Player actor, SpellAbility ability, Player target) {
        ability.setActivatingPlayer(actor);
        if (!((PlayerControllerAi) actor.getController()).playWithRollback(ability, action -> {
            if (target != null) action.getTargets().add(target);
        })) {
            throw new AssertionError("could not play " + ability);
        }
        finish(actor.getGame());
    }

    private static void playGrants(Board board) {
        play(board.actor(), grant(board.actor(), SpellAbility::isSpell), board.other());
        resolve(board.game());
        var land = grant(board.actor(), SpellAbility::isLandAbility);
        if (!land.canPlay()) throw new AssertionError("could not play the exiled land");
        land.resolve();
        finish(board.game());
    }

    private void run() {
        Board eruth = fixture(List.of(ERUTH, "Mountain"), List.of(),
                List.of("Lightning Bolt", "Forest", "Island"), List.of("Island"));
        draw(eruth.actor(), 1);
        checkpoint(eruth, "eruth", "exiled");
        Card host = eruth.actor().getCardsIn(ZoneType.Battlefield).get(0);
        eruth.game().getAction().moveToGraveyard(host, null);
        finish(eruth.game());
        checkpoint(eruth, "eruth", "source-gone");
        playGrants(eruth);
        checkpoint(eruth, "eruth", "played");
        Board expire = fixture(List.of(ERUTH, "Mountain"), List.of(),
                List.of("Lightning Bolt", "Forest", "Island"), List.of("Island"));
        draw(expire.actor(), 1);
        nextTurn(expire);
        checkpoint(expire, "eruth", "expired");
        Board empty = fixture(List.of(ERUTH), List.of(), List.of("Forest"), List.of("Island"));
        draw(empty.actor(), 2);
        checkpoint(empty, "eruth", "empty-library");

        Board mask = fixture(List.of(MASK), List.of(MASK),
                List.of("Forest", "Grizzly Bears"), List.of("Island", "Lightning Bolt"));
        Card first = mask.actor().getCardsIn(ZoneType.Battlefield).get(0);
        Card second = mask.other().getCardsIn(ZoneType.Battlefield).get(0);
        draw(mask.actor(), 1);
        chooseReplacement(mask.other(), second);
        draw(mask.other(), 1);
        checkpoint(mask, "mask", "both-sources");
        Card inHand = mask.game().getAction().moveToHand(first, null);
        finish(mask.game());
        checkpoint(mask, "mask", "one-source-gone");
        mask.game().getAction().moveToPlay(inHand, mask.actor(), null, AbilityKey.newMap());
        finish(mask.game());
        checkpoint(mask, "mask", "new-visit");
        chooseReplacement(mask.actor(), mask.actor().getCardsIn(ZoneType.Battlefield).get(0));
        draw(mask.actor(), 1);
        checkpoint(mask, "mask", "new-exile");
        nextTurn(mask);
        checkpoint(mask, "mask", "expired");

        Board shared = fixture(List.of(FATE, "Island"), List.of(),
                List.of("Wastes", "Plains"), List.of("Lightning Bolt", "Forest", "Island"));
        draw(shared.actor(), 2);
        draw(shared.other(), 1);
        checkpoint(shared, "shared", "exiled");
        addCard("Mountain", shared.actor());
        finish(shared.game());
        playGrants(shared);
        checkpoint(shared, "shared", "played");
        nextTurn(shared);
        checkpoint(shared, "shared", "next-turn");
        shared.game().getAction().moveToHand(shared.actor().getCardsIn(ZoneType.Battlefield).get(0), null);
        finish(shared.game());
        checkpoint(shared, "shared", "source-gone");

        Board contract = fixture(List.of(CONTRACT, "Swamp", "Swamp", "Swamp", "Swamp"), List.of(),
                List.of("Forest", "Island", "Swamp", "Lightning Bolt", "Grizzly Bears"), List.of("Island"));
        Card devil = contract.actor().getCardsIn(ZoneType.Battlefield).get(0);
        var drawing = devil.getSpellAbilities().stream().filter(a -> a.getApi() == ApiType.Draw).findFirst().orElseThrow();
        play(contract.actor(), drawing, null);
        resolve(contract.game());
        checkpoint(contract, "contract", "draw-seven");
        var returning = devil.getSpellAbilities().stream().filter(a -> a.getApi() == ApiType.ChangeZoneAll)
                .findFirst().orElseThrow();
        play(contract.actor(), returning, null);
        contract.game().getAction().moveToHand(devil, null);
        finish(contract.game());
        resolve(contract.game());
        checkpoint(contract, "contract", "returned");
    }

    public static void main(String[] args) {
        try {
            var trace = new DrawExileTrace();
            trace.initializeModel();
            trace.run();
        } catch (Throwable problem) {
            problem.printStackTrace();
            System.exit(1);
        }
    }
}
