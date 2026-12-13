package forge.ai.simulation;

import forge.ai.PlayerControllerAi;
import forge.game.Game;
import forge.game.GameEntity;
import forge.game.ability.AbilityKey;
import forge.game.ability.ApiType;
import forge.game.card.Card;
import forge.game.card.CardCollection;
import forge.game.card.CardCollectionView;
import forge.game.phase.PhaseType;
import forge.game.player.DelayedReveal;
import forge.game.player.Player;
import forge.game.replacement.ReplacementEffect;
import forge.game.spellability.SpellAbility;
import forge.game.zone.ZoneType;
import forge.util.collect.FCollectionView;
import java.util.ArrayList;
import java.util.Collections;
import java.util.Comparator;
import java.util.List;
import java.util.Map;
import java.util.StringJoiner;

public final class DrawLookTrace extends SimulationTest {
    private static final String TOMORROW = "Tomorrow, Azami's Familiar";
    private static final String SAGES = "Sages of the Anima";
    private static final String LICH = "Underrealm Lich";
    private static final String BOLT = "Lightning Bolt";
    private static final String DREAMS = "Underworld Dreams";
    private static final String ABUNDANCE = "Abundance";
    private static final String PAVEL = "Pavel Chekov, First Posting";

    private record Board(Game game, Player actor, Player other, List<String> reveals) {}
    private record RevealChoice(String filter, List<String> remainder) {}

    private Board fixture(String host, List<String> opposite, String... library) {
        Game game = initAndCreateGame();
        Player actor = game.getPlayers().get(0);
        Player other = game.getPlayers().get(1);
        actor.setTeam(0);
        other.setTeam(1);
        actor.setLife(20, null);
        other.setLife(20, null);
        addCard(host, actor);
        for (String card : opposite) addCard(card, other);
        for (String card : library) addCardToZone(card, actor, ZoneType.Library);
        addCardToZone("Island", other, ZoneType.Library);
        List<String> reveals = new ArrayList<>();
        other.dangerouslySetController(new PlayerControllerAi(game, other, other.getLobbyPlayer()) {
            @Override
            public void reveal(CardCollectionView cards, ZoneType zone, Player owner,
                    String messagePrefix, boolean addSuffix) {
                super.reveal(cards, zone, owner, messagePrefix, addSuffix);
                if (owner == actor && zone == ZoneType.Library) {
                    for (Card card : cards) reveals.add(card.getName());
                }
            }
        });
        game.getPhaseHandler().devModeSet(PhaseType.MAIN1, actor);
        finish(game);
        return new Board(game, actor, other, reveals);
    }

    private static void choose(Player player, String selected, List<String> remainder) {
        player.dangerouslySetController(new PlayerControllerAi(player.getGame(), player, player.getLobbyPlayer()) {
            @Override
            public <T extends GameEntity> T chooseSingleEntityForEffect(FCollectionView<T> options,
                    DelayedReveal reveal, SpellAbility ability, String title, boolean optional,
                    Player target, Map<String, Object> params) {
                if (ability.getApi() == ApiType.Dig && selected != null) {
                    for (T option : options) {
                        if (option.getName().equals(selected)) return option;
                    }
                    throw new AssertionError("missing selection " + selected);
                }
                return super.chooseSingleEntityForEffect(options, reveal, ability, title, optional, target, params);
            }

            @Override
            public CardCollectionView orderMoveToZoneList(CardCollectionView cards, ZoneType destination,
                    SpellAbility source) {
                if (source.getApi() != ApiType.Dig) return super.orderMoveToZoneList(cards, destination, source);
                return orderedCards(cards, remainder);
            }
        });
    }

    private static CardCollection orderedCards(CardCollectionView cards, List<String> order) {
        CardCollection ordered = new CardCollection();
        for (String name : order) {
            ordered.add(cards.stream().filter(card -> card.getName().equals(name)).findFirst().orElseThrow());
        }
        if (ordered.size() != cards.size()) throw new AssertionError("incomplete remainder order");
        return ordered;
    }

    private static void chooseRevealUntil(Player player, String preferredSource, RevealChoice... answers) {
        player.dangerouslySetController(new PlayerControllerAi(player.getGame(), player, player.getLobbyPlayer()) {
            private int next;
            private RevealChoice choice;

            @Override
            public ReplacementEffect chooseSingleReplacementEffect(List<ReplacementEffect> replacements) {
                if (preferredSource != null) {
                    for (ReplacementEffect replacement : replacements) {
                        if (replacement.getHostCard().getName().equals(preferredSource)) return replacement;
                    }
                }
                return super.chooseSingleReplacementEffect(replacements);
            }

            @Override
            public boolean confirmReplacementEffect(ReplacementEffect effect, SpellAbility ability,
                    GameEntity affected, String prompt) {
                if (ability == null || ability.getApi() != ApiType.GenericChoice) {
                    return super.confirmReplacementEffect(effect, ability, affected, prompt);
                }
                choice = answers[next++];
                return choice.filter() != null;
            }

            @Override
            public SpellAbility chooseSingleSpellForEffect(List<SpellAbility> spells, SpellAbility ability,
                    String title, Map<String, Object> params) {
                if (ability.getApi() == ApiType.GenericChoice) {
                    return spells.stream().filter(spell -> choice.filter().equals(spell.getParam("Valid")))
                            .findFirst().orElseThrow();
                }
                return super.chooseSingleSpellForEffect(spells, ability, title, params);
            }

            @Override
            public CardCollectionView orderMoveToZoneList(CardCollectionView cards, ZoneType destination,
                    SpellAbility source) {
                if (source.getApi() == ApiType.DigUntil) return orderedCards(cards, choice.remainder());
                return super.orderMoveToZoneList(cards, destination, source);
            }
        });
    }

    private static void finish(Game game) {
        game.getAction().checkStateEffects(true);
        while (game.getStack().addAllTriggeredAbilitiesToStack()) {
            // Announcement can add more triggered abilities.
        }
    }

    private static void draw(Board board, int count) {
        board.actor().drawCards(count);
        finish(board.game());
    }

    private static void resolve(Game game) {
        if (game.getStack().isEmpty()) throw new AssertionError("empty stack");
        game.getStack().resolveStack();
        finish(game);
    }

    private static void play(Player player, SpellAbility ability, Card target) {
        ability.setActivatingPlayer(player);
        if (!((PlayerControllerAi) player.getController()).playWithRollback(ability, action -> {
            if (target != null) action.getTargets().add(target);
        })) throw new AssertionError("could not play " + ability);
        finish(player.getGame());
    }

    private static String names(Iterable<Card> cards) {
        StringJoiner names = new StringJoiner(",");
        for (Card card : cards) names.add(card.getName());
        return names.toString();
    }

    private static void checkpoint(Board board, String label, String stage) {
        checkpoint(board, label, stage, 0);
    }

    private static void checkpoint(Board board, String label, String stage, int unorderedBottom) {
        if (board.game().isGameOver()) throw new AssertionError("unexpected game over in " + label);
        Player actor = board.actor();
        Card lich = actor.getCardsIn(ZoneType.Battlefield).stream()
                .filter(card -> card.getName().equals(LICH)).findFirst().orElse(null);
        List<Card> graveyard = new ArrayList<>(actor.getCardsIn(ZoneType.Graveyard));
        Collections.reverse(graveyard);
        List<Card> library = new ArrayList<>(actor.getCardsIn(ZoneType.Library));
        library.subList(library.size() - unorderedBottom, library.size()).sort(Comparator.comparing(Card::getName));
        System.out.printf("TRACE draw-look|%s|%s|%s|%s|%s|%d|%b|%b|%d|%s%n", label, stage,
                names(actor.getCardsIn(ZoneType.Hand)), names(library),
                names(graveyard), actor.getLife(), lich != null && lich.isTapped(),
                lich != null && lich.hasKeyword("Indestructible"), board.game().getStack().size(),
                String.join(",", board.reveals()));
    }

    private void runRevealUntil() {
        Board land = fixture(ABUNDANCE, List.of(DREAMS), "Grizzly Bears", BOLT, "Forest", "Swamp", "Island");
        chooseRevealUntil(land.actor(), null, new RevealChoice("Card.Land", List.of(BOLT, "Grizzly Bears")));
        draw(land, 1);
        checkpoint(land, "abundance", "land");

        Board mixed = fixture(ABUNDANCE, List.of(DREAMS), "Forest", "Island", "Grizzly Bears", "Swamp");
        chooseRevealUntil(mixed.actor(), null, new RevealChoice(null, List.of()),
                new RevealChoice("Card.nonLand", List.of("Island")));
        draw(mixed, 2);
        checkpoint(mixed, "abundance", "declined-then-nonland");

        Board noMatch = fixture(ABUNDANCE, List.of(), "Island", "Swamp", "Forest");
        chooseRevealUntil(noMatch.actor(), null, new RevealChoice("Card.nonLand", List.of("Forest", "Island", "Swamp")));
        draw(noMatch, 1);
        checkpoint(noMatch, "abundance", "no-match");

        Board empty = fixture(ABUNDANCE, List.of());
        chooseRevealUntil(empty.actor(), null, new RevealChoice("Card.nonLand", List.of()));
        draw(empty, 1);
        checkpoint(empty, "abundance", "empty-library");

        Board random = fixture(PAVEL, List.of(), "Grizzly Bears", BOLT, "Forest", "Swamp");
        addCard(ABUNDANCE, random.actor());
        finish(random.game());
        chooseRevealUntil(random.actor(), ABUNDANCE, new RevealChoice(null, List.of()),
                new RevealChoice("Card.Land", List.of()));
        draw(random, 1);
        checkpoint(random, "pavel", "after-decline", 2);
    }

    private static void activateLich(Board board, Card lich) {
        var ability = lich.getSpellAbilities().stream().filter(a -> a.getApi() == ApiType.Pump)
                .findFirst().orElseThrow();
        play(board.actor(), ability, null);
    }

    private void run() {
        Board tomorrow = fixture(TOMORROW, List.of(DREAMS), "Forest", BOLT, "Island", "Swamp", "Mountain");
        choose(tomorrow.actor(), BOLT, List.of("Island", "Forest"));
        draw(tomorrow, 1);
        checkpoint(tomorrow, "tomorrow", "selected");
        Board shortLibrary = fixture(TOMORROW, List.of(), "Forest");
        draw(shortLibrary, 3);
        checkpoint(shortLibrary, "tomorrow", "short-library");

        Board sages = fixture(SAGES, List.of(DREAMS), "Grizzly Bears", "Forest", "Llanowar Elves", "Swamp");
        draw(sages, 1);
        checkpoint(sages, "sages", "creatures");
        Board noCreatures = fixture(SAGES, List.of(), "Forest", "Island", "Swamp", "Mountain");
        choose(noCreatures.actor(), null, List.of("Island", "Forest", "Swamp"));
        draw(noCreatures, 1);
        checkpoint(noCreatures, "sages", "no-creatures");

        Board lich = fixture(LICH, List.of("Mountain", DREAMS), "Forest", BOLT, "Island", "Swamp");
        choose(lich.actor(), BOLT, List.of("Island", "Forest"));
        draw(lich, 1);
        checkpoint(lich, "lich", "looked");
        Card host = lich.actor().getCardsIn(ZoneType.Battlefield).get(0);
        Card bolt = addCardToZone(BOLT, lich.other(), ZoneType.Hand);
        play(lich.other(), bolt.getSpellAbilities().get(0), host);
        activateLich(lich, host);
        checkpoint(lich, "lich", "paid");
        resolve(lich.game());
        checkpoint(lich, "lich", "protected");
        resolve(lich.game());
        checkpoint(lich, "lich", "survived");
        if (!lich.actor().getCardsIn(ZoneType.Battlefield).contains(host)) {
            throw new AssertionError("Lich died to Lightning Bolt");
        }
        host.setDamage(0);
        lich.game().getEndOfTurn().executeUntil();
        lich.game().getCleanup().executeUntil();
        lich.game().onCleanupPhase();
        lich.game().getPhaseHandler().devModeSet(PhaseType.UPKEEP, lich.other(), 2);
        finish(lich.game());
        checkpoint(lich, "lich", "expired");

        Board revisit = fixture(LICH, List.of(), "Island");
        Card oldHost = revisit.actor().getCardsIn(ZoneType.Battlefield).get(0);
        activateLich(revisit, oldHost);
        Card inHand = revisit.game().getAction().moveToHand(oldHost, null);
        finish(revisit.game());
        revisit.game().getAction().moveToPlay(inHand, revisit.actor(), null, AbilityKey.newMap());
        finish(revisit.game());
        resolve(revisit.game());
        checkpoint(revisit, "lich", "new-visit");
    }

    public static void main(String[] args) {
        try {
            var trace = new DrawLookTrace();
            trace.initializeModel();
            trace.run();
            trace.runRevealUntil();
        } catch (Throwable problem) {
            problem.printStackTrace();
            System.exit(1);
        }
    }
}
