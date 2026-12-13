package forge.ai.simulation;

import forge.ai.PlayerControllerAi;
import forge.game.Game;
import forge.game.GameEntity;
import forge.game.ability.AbilityFactory;
import forge.game.ability.AbilityKey;
import forge.game.ability.ApiType;
import forge.game.ability.effects.MillEffect;
import forge.game.card.Card;
import forge.game.card.CardCollection;
import forge.game.card.CardCollectionView;
import forge.game.card.CounterType;
import forge.game.phase.PhaseType;
import forge.game.player.Player;
import forge.game.replacement.ReplacementEffect;
import forge.game.spellability.SpellAbility;
import forge.game.zone.ZoneType;
import java.util.List;
import java.util.Map;

public final class VoidwalkerTrace extends SimulationTest {
    private static final String DAUTHI = "Dauthi Voidwalker";
    private static final CounterType VOID = CounterType.getType("VOID");

    private Game fixture() {
        Game game = initAndCreateGame();
        Player one = game.getPlayers().getFirst(), two = game.getPlayers().getLast();
        one.setTeam(0);
        two.setTeam(1);
        one.setLife(20, null);
        two.setLife(20, null);
        game.getPhaseHandler().devModeSet(PhaseType.MAIN1, one, 1);
        return game;
    }

    private static void finish(Game game) {
        game.getAction().checkStateEffects(true);
        while (game.getStack().addAllTriggeredAbilitiesToStack()) { }
    }

    private static void resolveTop(Game game) {
        game.getStack().resolveStack();
        finish(game);
    }

    private static void resolve(Game game) {
        while (!game.getStack().isEmpty()) resolveTop(game);
    }

    private void library(Player player, String... topFirst) {
        for (String name : List.of(topFirst).reversed()) {
            Card card = addCardToZone(name, player, ZoneType.Library);
            player.getGame().getAction().moveToLibrary(card, 0, null);
        }
    }

    private static void mill(Player player, Card cause, int count) {
        SpellAbility ability = AbilityFactory.getAbility("DB$ Mill | Defined$ You | NumCards$ " + count, cause);
        ability.setActivatingPlayer(player);
        new MillEffect().resolve(ability);
        finish(player.getGame());
    }

    private Card walker(Player player) {
        Card host = addCard(DAUTHI, player);
        host.setSickness(false);
        finish(player.getGame());
        return host;
    }

    private static void announce(Player player, SpellAbility ability, Object target) {
        ability.setActivatingPlayer(player);
        if (!((PlayerControllerAi) player.getController()).playWithRollback(ability, cast -> {
            if (target instanceof SpellAbility spell) {
                cast.resetTargets();
                cast.getTargets().add(spell);
            } else if (target instanceof GameEntity entity) {
                cast.resetTargets();
                cast.getTargets().add(entity);
            }
        })) throw new AssertionError("Could not announce " + ability);
        finish(player.getGame());
    }

    private SpellAbility cast(Player player, String name, Object target) {
        Card host = addCardToZone(name, player, ZoneType.Hand);
        SpellAbility spell = host.getFirstSpellAbility();
        announce(player, spell, target);
        return spell;
    }

    private static SpellAbility activate(Player player, Card host) {
        SpellAbility activation = host.getSpellAbilities().stream()
                .filter(ability -> ability.getApi() == ApiType.ChooseCard)
                .findFirst().orElseThrow();
        announce(player, activation, null);
        if (host.isInPlay()) throw new AssertionError("Voidwalker was not sacrificed");
        return activation;
    }

    private static Card exiled(Player owner, String name) {
        return owner.getCardsIn(ZoneType.Exile).stream()
                .filter(card -> card.getName().equals(name)).findFirst().orElseThrow();
    }

    private static SpellAbility granted(Player chooser, Card card) {
        return card.getAllPossibleAbilities(chooser, false).stream()
                .filter(ability -> ability.getMayPlay() != null).findFirst().orElseThrow();
    }

    private static long marked(Player owner) {
        return owner.getCardsIn(ZoneType.Exile).stream().filter(card -> card.getCounters(VOID) == 1).count();
    }

    private static void pick(Player player, String name, int size) {
        Game game = player.getGame();
        player.runWithController(() -> resolveTop(game), new PlayerControllerAi(game, player, player.getLobbyPlayer()) {
            @Override
            public CardCollectionView chooseCardsForEffect(CardCollectionView options, SpellAbility ability,
                    String title, int min, int max, boolean optional, Map<String, Object> params) {
                if (options.size() != size) throw new AssertionError("Unexpected number of choices");
                Card selected = options.stream().filter(card -> card.getName().equals(name)).findFirst().orElseThrow();
                return new CardCollection(selected);
            }
        });
    }

    private void millAndCounter() {
        Game game = fixture();
        Player one = game.getPlayers().getFirst(), two = game.getPlayers().getLast();
        Card host = walker(one);
        addCards("Island", 2, one);
        addCard("Mountain", two);
        library(one, "Forest");
        library(two, "Grizzly Bears", "Island");
        mill(one, host, 1);
        mill(two, host, 2);
        SpellAbility shock = cast(two, "Shock", one);
        cast(one, "Counterspell", shock);
        resolve(game);
        System.out.printf("TRACE voidwalker|mill-and-counter|%d|%d%n",
                marked(two), one.getCardsIn(ZoneType.Graveyard).size());
    }

    private void simultaneous() {
        Game game = fixture();
        Player one = game.getPlayers().getFirst(), two = game.getPlayers().getLast();
        walker(one);
        addCards("Plains", 4, one);
        addCard("Doomed Traveler", two);
        cast(one, "Wrath of God", null);
        resolve(game);
        if (!two.getCreaturesInPlay().isEmpty()) throw new AssertionError("The exile should prevent the death trigger");
        boolean died = one.getCardsIn(ZoneType.Graveyard).stream().anyMatch(card -> card.getName().equals(DAUTHI));
        System.out.printf("TRACE voidwalker|simultaneous-destruction|%b|%d%n",
                died, exiled(two, "Doomed Traveler").getCounters(VOID));
    }

    private void token() {
        Game game = fixture();
        Player one = game.getPlayers().getFirst(), two = game.getPlayers().getLast();
        walker(one);
        addCard("Mountain", one);
        Card traveler = addCard("Doomed Traveler", two);
        Card copier = addCard("Kiki-Jiki, Mirror Breaker", two);
        copier.setSickness(false);
        SpellAbility ability = copier.getSpellAbilities().stream()
                .filter(activation -> activation.getApi() == ApiType.CopyPermanent).findFirst().orElseThrow();
        announce(two, ability, traveler);
        resolve(game);
        Card token = two.getCreaturesInPlay().stream().filter(Card::isToken).findFirst().orElseThrow();
        cast(one, "Shock", token);
        resolve(game);
        long spirits = two.getCreaturesInPlay().stream().filter(card -> card.getType().hasSubtype("Spirit")).count();
        System.out.printf("TRACE voidwalker|token-dies|%d|%d%n", spirits, two.getCardsIn(ZoneType.Exile).size());
    }

    private void competing(boolean first) {
        Game game = fixture();
        Player one = game.getPlayers().getFirst(), two = game.getPlayers().getLast();
        walker(one);
        addCard("Rest in Peace", one);
        Card bear = addCard("Grizzly Bears", two);
        finish(game);
        two.runWithController(() -> game.getAction().moveToGraveyard(bear, null, AbilityKey.newMap()),
                new PlayerControllerAi(game, two, two.getLobbyPlayer()) {
                    @Override
                    public ReplacementEffect chooseSingleReplacementEffect(List<ReplacementEffect> options) {
                        String wanted = first ? DAUTHI : "Rest in Peace";
                        return options.stream().filter(effect -> effect.getHostCard().getName().equals(wanted))
                                .findFirst().orElseThrow();
                    }
                });
        finish(game);
        System.out.printf("TRACE voidwalker|competing-%b|%d%n", first, exiled(two, "Grizzly Bears").getCounters(VOID));
    }

    private void chooseAndCast() {
        Game game = fixture();
        Player one = game.getPlayers().getFirst(), two = game.getPlayers().getLast();
        Card host = walker(one);
        library(two, "Shock", "Grizzly Bears");
        mill(two, host, 2);
        Card shock = exiled(two, "Shock");
        activate(one, host);
        if (!shock.mayPlay(one).isEmpty()) throw new AssertionError("Premature play permission");
        pick(one, "Shock", 2);
        if (!exiled(two, "Grizzly Bears").mayPlay(one).isEmpty()) throw new AssertionError("Grant affects one card");
        announce(one, granted(one, shock), two);
        resolve(game);
        Card resolved = two.getCardsIn(ZoneType.Graveyard).stream()
                .filter(card -> card.getName().equals("Shock")).findFirst().orElseThrow();
        if (resolved.getCounters(VOID) != 0) throw new AssertionError("The void counter should have left with the exile visit");
        System.out.printf("TRACE voidwalker|choose-and-cast|%d|%d|%d%n",
                2, two.getLife(), exiled(two, "Grizzly Bears").getCounters(VOID));
    }

    private void counterAbility() {
        Game game = fixture();
        Player one = game.getPlayers().getFirst(), two = game.getPlayers().getLast();
        Card host = walker(one);
        addCard("Island", two);
        library(two, "Shock");
        mill(two, host, 1);
        activate(one, host);
        cast(two, "Stifle", game.getStack().peekAbility());
        resolve(game);
        System.out.printf("TRACE voidwalker|ability-countered|%d|%d%n",
                exiled(two, "Shock").mayPlay(one).size(), marked(two));
    }

    private void newExileVisit() {
        Game game = fixture();
        Player one = game.getPlayers().getFirst(), two = game.getPlayers().getLast();
        Card host = walker(one), other = walker(one);
        library(two, "Shock");
        mill(two, host, 1);
        Card shock = exiled(two, "Shock");
        activate(one, host);
        pick(one, "Shock", 1);
        announce(one, granted(one, shock), two);
        resolve(game);
        Card returned = exiled(two, "Shock");
        int available = returned.mayPlay(one).size();
        activate(one, other);
        pick(one, "Shock", 1);
        if (returned.mayPlay(one).isEmpty()) throw new AssertionError("Expected new play permission");
        System.out.printf("TRACE voidwalker|new-exile-visit|%d|%d%n", available, returned.getCounters(VOID));
    }

    private void land(boolean play) {
        Game game = fixture();
        Player one = game.getPlayers().getFirst(), two = game.getPlayers().getLast();
        Card host = walker(one);
        Card nextLand = addCardToZone("Mountain", one, ZoneType.Hand);
        library(two, "Forest");
        mill(two, host, 1);
        Card forest = exiled(two, "Forest");
        activate(one, host);
        pick(one, "Forest", 1);
        SpellAbility permission = granted(one, forest);
        if (play) {
            if (!one.canPlayLand(forest, false, permission)) throw new AssertionError("The granted land is not playable");
            Card entered = one.playLand(forest, permission);
            boolean extra = one.canPlayLand(nextLand, false, nextLand.getFirstSpellAbility());
            Card died = game.getAction().moveToGraveyard(entered, null, AbilityKey.newMap());
            if (!two.getCardsIn(ZoneType.Graveyard).contains(died)) throw new AssertionError("Owner must recover the land");
            System.out.printf("TRACE voidwalker|land-played|%b|%d%n", extra, died.getCounters(VOID));
        } else {
            game.getEndOfTurn().executeUntil();
            finish(game);
            System.out.printf("TRACE voidwalker|land-expired|%d|%d%n", forest.mayPlay(one).size(), forest.getCounters(VOID));
        }
    }

    public static void main(String[] args) {
        try {
            VoidwalkerTrace trace = new VoidwalkerTrace();
            trace.initializeModel();
            trace.millAndCounter();
            trace.simultaneous();
            trace.token();
            trace.competing(false);
            trace.competing(true);
            trace.chooseAndCast();
            trace.counterAbility();
            trace.newExileVisit();
            trace.land(true);
            trace.land(false);
            System.exit(0);
        } catch (Throwable error) {
            error.printStackTrace();
            System.exit(1);
        }
    }
}
