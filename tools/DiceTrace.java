package forge.ai.simulation;

import forge.StaticData;
import forge.ai.ComputerUtil;
import forge.ai.PlayerControllerAi;
import forge.game.Game;
import forge.game.GameEntity;
import forge.game.ability.AbilityFactory;
import forge.game.ability.AbilityKey;
import forge.game.ability.AbilityUtils;
import forge.game.ability.ApiType;
import forge.game.ability.effects.RollDiceEffect;
import forge.game.card.Card;
import forge.game.card.CardCollection;
import forge.game.card.CardCollectionView;
import forge.game.card.CardZoneTable;
import forge.game.card.CounterEnumType;
import forge.game.phase.PhaseType;
import forge.game.player.DelayedReveal;
import forge.game.player.Player;
import forge.game.spellability.SpellAbility;
import forge.game.trigger.WrappedAbility;
import forge.game.zone.ZoneType;
import forge.util.MyRandom;
import forge.util.collect.FCollectionView;

import java.util.List;
import java.util.Map;
import java.util.Random;
import java.util.stream.Collectors;

/** Execute pinned printed die rolls and report the resulting game state. */
public final class DiceTrace extends SimulationTest {
    private Game prepare(PhaseType phase) {
        var game = initAndCreateGame();
        var player = game.getPlayers().get(1);
        player.setTeam(1);
        game.getPlayers().get(0).setTeam(0);
        for (int i = 0; i < 10; i++) addCardToZone("Island", player, ZoneType.Library);
        game.getPhaseHandler().devModeSet(phase, player);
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

    private static void force(int... faces) {
        forceBits(1, faces);
    }

    private static void forceBits(int shift, int... faces) {
        // CountingRandom obtains its 31 bits from the top bits of the delegate's nextInt.
        MyRandom.setRandom(new Random(0) {
            private int index;
            @Override
            public int nextInt() {
                return index < faces.length ? (faces[index++] - 1) << shift : super.nextInt();
            }
        });
    }

    private static long tokens(Player player, String kind) {
        return player.getCardsIn(ZoneType.Battlefield).stream()
                .filter(card -> card.isToken() && card.getType().hasSubtype(kind)).count();
    }

    private SpellAbility handSpell(String name, Player player) {
        var spell = addCardToZone(name, player, ZoneType.Hand).getFirstSpellAbility();
        spell.setActivatingPlayer(player);
        return spell;
    }

    private void contact(int face) {
        var game = prepare(PhaseType.MAIN1);
        var player = game.getPlayers().get(1);
        addCard("Feywild Trickster", player);
        var spell = handSpell("Contact Other Plane", player);
        finish(game);
        force(face);
        AbilityUtils.resolve(spell);
        finish(game);
        int draws = player.getCardsIn(ZoneType.Hand).size() - 1;
        if (game.getStack().size() != 1 || tokens(player, "Dragon") != 0) {
            throw new AssertionError("Expected the trigger to follow the spell's roll effects");
        }
        resolve(game);
        System.out.printf("TRACE dice|contact-%d|%d|%d|%d%n",
                face, player.getScryThisTurn(), draws, tokens(player, "Dragon"));
    }

    private void several() {
        var game = prepare(PhaseType.MAIN1);
        var player = game.getPlayers().get(1);
        var dino = addCard("Resolute Veggiesaur", player);
        addCard("Chittering Doom", player);
        addCard("Feywild Trickster", player);
        var spell = handSpell("Circuits Act", player);
        finish(game);
        force(6, 5, 6);
        AbilityUtils.resolve(spell);
        finish(game);
        if (game.getStack().size() != 5) throw new AssertionError("Expected five dice triggers");
        resolve(game);
        System.out.printf("TRACE dice|several|%d|%d|%d|%d%n", tokens(player, "Clown"),
                tokens(player, "Squirrel"), tokens(player, "Dragon"), dino.getCounters(CounterEnumType.P1P1));
    }

    private void advantage() {
        var game = prepare(PhaseType.MAIN1);
        var player = game.getPlayers().get(1);
        var squirrel = addCard("Steel Squirrel", player);
        var acrobats = addCard("Atomwheel Acrobats", player);
        addCard("Pixie Guide", player);
        var wyll = addCard("Wyll, Blade of Frontiers", player);
        for (int i = 0; i < 6; i++) addCard("Island", player);
        finish(game);
        var ability = squirrel.getSpellAbilities().stream().filter(a -> a.getApi() == ApiType.RollDice).findFirst().orElseThrow();
        ability.setActivatingPlayer(player);
        if (!((PlayerControllerAi) player.getController()).playWithRollback(ability, null)) {
            throw new AssertionError("Could not pay for Steel Squirrel");
        }
        force(6, 2, 1);
        resolve(game);
        System.out.printf("TRACE dice|advantage|%d|%d|%d|%d%n", player.getDiceRollsThisTurn().get(0),
                squirrel.getNetPower(), acrobats.getCounters(CounterEnumType.P1P1), wyll.getCounters(CounterEnumType.P1P1));
    }

    private void thirdKept() {
        var game = prepare(PhaseType.MAIN1);
        var player = game.getPlayers().get(1);
        addCard("Pixie Guide", player);
        var dino = addCard("Resolute Veggiesaur", player);
        finish(game);
        for (int kept = 1; kept <= 3; kept++) {
            force(1, kept + 2);
            RollDiceEffect.rollDiceForPlayer(null, player, 1, 6);
            finish(game);
            resolve(game);
        }
        if (player.getDiceRollsThisTurn().size() != 3) throw new AssertionError("Expected three kept dice");
        System.out.printf("DIVERGENCE dice|third-kept|%d%n", dino.getCounters(CounterEnumType.P1P1));
    }

    private void naturalTwenty() {
        var game = prepare(PhaseType.MAIN1);
        var player = game.getPlayers().get(1);
        addCardToZone("Critical Hit", player, ZoneType.Graveyard);
        var source = addCard("Grizzly Bears", player);
        finish(game);
        var modified = AbilityFactory.getAbility("DB$ RollDice | Sides$ 20 | Modifier$ 1", source);
        modified.setActivatingPlayer(player);
        force(19);
        AbilityUtils.resolve(modified);
        finish(game);
        int modifiedTriggers = game.getStack().size();
        force(20);
        RollDiceEffect.rollDiceForPlayer(null, player, 1, 20);
        finish(game);
        resolve(game);
        System.out.printf("TRACE dice|natural-twenty|%d|%d%n", modifiedTriggers, player.getCardsIn(ZoneType.Hand).size());
    }

    private void car() {
        var game = prepare(PhaseType.MAIN1);
        var player = game.getPlayers().get(1);
        for (int i = 0; i < 3; i++) addCard("Island", player);
        var spell = handSpell("Clown Car", player);
        spell.setXManaCostPaid(3);
        finish(game);
        if (!((PlayerControllerAi) player.getController()).playWithRollback(spell, null)) {
            throw new AssertionError("Could not cast Clown Car for X=3");
        }
        force(6, 2, 1);
        resolve(game);
        Card car = player.getCardsIn(ZoneType.Battlefield).stream()
                .filter(c -> c.getName().equals("Clown Car")).findFirst().orElseThrow();
        System.out.printf("TRACE dice|car|%d|%d%n", tokens(player, "Clown"), car.getCounters(CounterEnumType.P1P1));
    }

    private void ward() {
        var game = prepare(PhaseType.UNTAP);
        var player = game.getPlayers().get(1);
        addCard("Netherese Puzzle-Ward", player);
        finish(game);
        if (!game.getPhaseHandler().devAdvanceToPhase(PhaseType.UPKEEP, () -> finish(game))) {
            throw new AssertionError("Could not enter upkeep");
        }
        finish(game);
        forceBits(30, 4);
        resolve(game);
        System.out.printf("TRACE dice|ward|%d|%d|%d%n", player.getDiceRollsThisTurn().get(0),
                player.getScryThisTurn(), player.getCardsIn(ZoneType.Hand).size());
    }

    private static void ordinaryRoll(Game game, Player player, int sides, int face) {
        force(face);
        RollDiceEffect.rollDiceForPlayer(null, player, 1, sides);
        finish(game);
    }

    private static void activateRoll(Player player, Card host) {
        var ability = host.getSpellAbilities().stream().filter(a -> a.getApi() == ApiType.RollDice)
                .findFirst().orElseThrow();
        ability.setActivatingPlayer(player);
        if (!((PlayerControllerAi) player.getController()).playWithRollback(ability, null)) {
            throw new AssertionError("Could not pay to activate " + host);
        }
    }

    private void herald(int face) {
        var game = prepare(PhaseType.MAIN1);
        var player = game.getPlayers().get(1);
        var opponent = game.getPlayers().get(0);
        var host = addCard("Herald of Hadar", player);
        for (int i = 0; i < 6; i++) addCard("Swamp", player);
        finish(game);
        int life = player.getLife();
        int opposingLife = opponent.getLife();
        activateRoll(player, host);
        if (!player.getDiceRollsThisTurn().isEmpty()) throw new AssertionError("Rolled before resolving");
        force(face);
        resolve(game);
        System.out.printf("TRACE dice|herald-%d|%d|%d|%d%n", face, player.getLife() - life,
                opposingLife - opponent.getLife(), tokens(player, "Treasure"));
    }

    private void vegetation() {
        var game = prepare(PhaseType.MAIN1);
        var player = game.getPlayers().get(1);
        var host = addCard("Vegetation Abomination", player);
        host.setSickness(false);
        finish(game);
        int life = player.getLife();
        activateRoll(player, host);
        int graveyard = player.getCardsIn(ZoneType.Graveyard).size();
        if (player.getLife() != life) throw new AssertionError("Gained life before resolving");
        force(6);
        resolve(game);
        System.out.printf("TRACE dice|vegetation|%d|%d%n", graveyard, player.getLife() - life);
    }

    private void investigator(int face) {
        var game = prepare(PhaseType.MAIN1);
        var player = game.getPlayers().get(1);
        player.getZone(ZoneType.Library).removeAllCards(true);
        for (String name : List.of("Plains", "Mountain", "Forest", "Swamp")) {
            addCardToZone(name, player, ZoneType.Library);
        }
        var host = addCard("Arcane Investigator", player);
        for (int i = 0; i < 6; i++) addCard("Island", player);
        finish(game);
        player.dangerouslySetController(new PlayerControllerAi(game, player, player.getLobbyPlayer()) {
            @Override
            public <T extends GameEntity> T chooseSingleEntityForEffect(FCollectionView<T> options,
                    DelayedReveal reveal, SpellAbility ability, String title, boolean optional,
                    Player target, Map<String, Object> params) {
                if (ability.getApi() == ApiType.Dig) {
                    return options.stream().filter(c -> c.getName().equals("Mountain")).findFirst().orElseThrow();
                }
                return super.chooseSingleEntityForEffect(options, reveal, ability, title, optional, target, params);
            }

            @Override
            public CardCollectionView orderMoveToZoneList(CardCollectionView cards, ZoneType destination,
                    SpellAbility source) {
                if (source.getApi() != ApiType.Dig) return super.orderMoveToZoneList(cards, destination, source);
                var order = new CardCollection();
                for (String name : List.of("Forest", "Plains")) {
                    order.add(cards.stream().filter(c -> c.getName().equals(name)).findFirst().orElseThrow());
                }
                return order;
            }
        });
        activateRoll(player, host);
        force(face);
        resolve(game);
        System.out.printf("TRACE dice|investigator-%d|%s|%s%n", face, player.getCardsIn(ZoneType.Hand).getFirst().getName(),
                player.getCardsIn(ZoneType.Library).stream().map(Card::getName).collect(Collectors.joining(",")));
    }

    private void groundPounder() {
        var game = prepare(PhaseType.MAIN1);
        var player = game.getPlayers().get(1);
        var host = addCard("Ground Pounder", player);
        for (int i = 0; i < 4; i++) addCard("Forest", player);
        finish(game);
        activateRoll(player, host);
        force(6);
        game.getStack().resolveStack();
        finish(game);
        int power = host.getNetPower();
        int waiting = game.getStack().size();
        resolve(game);
        System.out.printf("TRACE dice|ground-pounder|%d|%d|%b%n", power, waiting,
                host.hasKeyword(forge.game.keyword.Keyword.TRAMPLE));
    }

    private void luck(int count, boolean lastOdd) {
        var game = prepare(PhaseType.MAIN1);
        var player = game.getPlayers().get(1);
        var luck = addCard("Luck Bobblehead", player);
        for (int i = 0; i < 7; i++) addCard("Charisma Bobblehead", player);
        addCard("Charisma Bobblehead", game.getPlayers().get(0));
        addCard("Island", player);
        finish(game);
        activateRoll(player, luck);
        if (count == 7) game.getAction().moveToGraveyard(luck, null);
        force(6, 6, 6, 6, 6, 6, 6, lastOdd ? 5 : 6);
        resolve(game);
        if (player.getCardsIn(ZoneType.Battlefield).stream()
                .anyMatch(card -> card.isToken() && card.getType().hasSubtype("Treasure") && !card.isTapped())) {
            throw new AssertionError("Luck Bobblehead created an untapped Treasure");
        }
        System.out.printf("TRACE dice|luck-%d%s|%d|%d|%b%n", count, lastOdd ? "-odd" : "", player.getDiceRollsThisTurn().size(),
                tokens(player, "Treasure"), player.hasWon());
    }

    private static void floatMana(Player player, Card source, String color) {
        var mana = source.getSpellAbilities().stream().filter(SpellAbility::isManaAbility).findFirst().orElseThrow();
        mana.setActivatingPlayer(player);
        mana.getManaPart().setExpressChoice(color);
        if (!((PlayerControllerAi) player.getController()).playWithRollback(mana, null)) {
            throw new AssertionError("Could not float mana from " + source);
        }
    }

    private void house(String mode) {
        var game = prepare(PhaseType.MAIN1);
        var player = game.getPlayers().get(1);
        var house = addCard("Mr. House, President and CEO", player);
        house.setSickness(false);
        if (mode.equals("direct") || mode.equals("floating") || mode.equals("petal")) {
            addCard("Island", player);
            addCard("Island", player);
        }
        if (mode.equals("petal")) {
            addCard("Island", player);
            addCard("Lotus Petal", player);
        }
        int startingTreasures = switch (mode) {
            case "petal" -> 0;
            case "spare" -> 5;
            case "filter" -> 1;
            default -> 2;
        };
        if (startingTreasures > 0) {
            var create = AbilityFactory.getAbility("DB$ Token | TokenScript$ c_a_treasure_sac | TokenAmount$ " + startingTreasures, house);
            create.setActivatingPlayer(player);
            AbilityUtils.resolve(create);
        }
        finish(game);
        if (mode.equals("floating") || mode.equals("spare") || mode.equals("filter")) {
            var treasures = player.getCardsIn(ZoneType.Battlefield).stream()
                    .filter(card -> card.isToken() && card.getType().hasSubtype("Treasure")).toList();
            for (Card treasure : treasures) floatMana(player, treasure, "U");
        }
        if (mode.equals("filter")) {
            floatMana(player, addCard("Darkwater Catacombs", player), "U B");
            addCard("Island", player);
            addCard("Island", player);
        }
        activateRoll(player, house);
        int spare = player.getManaPool().totalMana();
        if (tokens(player, "Treasure") != 0 || !player.getDiceRollsThisTurn().isEmpty()) {
            throw new AssertionError("Expected the cost to be paid before any dice roll");
        }
        force(6, 5, 6, 6, 5);
        resolve(game);
        System.out.printf("TRACE dice|house-%s|%d|%d|%d|%d%n", mode, player.getDiceRollsThisTurn().size(),
                tokens(player, "Robot"), tokens(player, "Treasure"), spare);
    }

    private void deeKay() {
        var game = prepare(PhaseType.MAIN1);
        var player = game.getPlayers().get(1);
        var opponent = game.getPlayers().get(0);
        addCard("Dee Kay, Finder of the Lost", player);
        var ring = addCard("Sol Ring", player);
        addCardToZone("Grizzly Bears", player, ZoneType.Graveyard);
        var elves = addCardToZone("Llanowar Elves", player, ZoneType.Graveyard);
        var spider = addCardToZone("Giant Spider", opponent, ZoneType.Graveyard);
        player.dangerouslySetController(new PlayerControllerAi(game, player, player.getLobbyPlayer()) {
            @Override
            public boolean chooseBinary(SpellAbility sa, String message, BinaryChoiceType kind, Boolean defaultValue) {
                if (kind == BinaryChoiceType.TapOrUntap) {
                    return !ring.isTapped() && player.getDiceRollsThisTurn().size() == 3;
                }
                return super.chooseBinary(sa, message, kind, defaultValue);
            }

            @Override
            public void orderAndPlaySimultaneousSa(List<SpellAbility> abilities) {
                for (SpellAbility ability : abilities) {
                    if (!ability.usesTargeting()) {
                        super.orderAndPlaySimultaneousSa(List.of(ability));
                        continue;
                    }
                    boolean returnCreature = player.getDiceRollsThisTurn().getLast() == 6;
                    Card target = returnCreature ? elves : ring;
                    if (!ability.canTarget(target) || returnCreature && ability.canTarget(spider)) {
                        throw new AssertionError("Unexpected target legality for " + ability);
                    }
                    ability.getTargets().add(target);
                    if (!ComputerUtil.playStack(ability, player, game)) {
                        throw new AssertionError("Could not announce " + ability);
                    }
                }
            }
        });
        finish(game);
        int life = player.getLife();
        int opposingLife = opponent.getLife();
        ordinaryRoll(game, player, 20, 2);
        resolve(game);
        System.out.printf("TRACE dice|dee-kay-drain|%d|%d%n", player.getLife() - life,
                opposingLife - opponent.getLife());
        for (int i = 0; i < 3; i++) {
            ordinaryRoll(game, player, 20, 4);
            if (game.getStack().size() != 1) throw new AssertionError("Expected a targeted tap trigger");
            resolve(game);
            System.out.printf("TRACE dice|dee-kay-tap-%d|%b%n", i, ring.isTapped());
        }
        ordinaryRoll(game, player, 20, 6);
        if (game.getStack().size() != 1) throw new AssertionError("Expected a targeted return trigger");
        resolve(game);
        System.out.printf("TRACE dice|dee-kay-return|%s%n", player.getCardsIn(ZoneType.Hand).getFirst().getName());
    }

    private void brazenDwarf() {
        var game = prepare(PhaseType.MAIN1);
        var player = game.getPlayers().get(1);
        var opponent = game.getPlayers().get(0);
        var dwarf = addCard("Brazen Dwarf", player);
        var spell = handSpell("Circuits Act", player);
        finish(game);
        int life = opponent.getLife();
        force(6, 6, 5);
        AbilityUtils.resolve(spell);
        finish(game);
        int triggers = game.getStack().size();
        game.getAction().moveToGraveyard(dwarf, null);
        resolve(game);
        System.out.printf("TRACE dice|dwarf|%d|%d%n", triggers, life - opponent.getLife());
    }

    private void lifetimePass() {
        var game = prepare(PhaseType.MAIN1);
        var player = game.getPlayers().get(1);
        String name = "\"Lifetime\" Pass Holder";
        var printing = StaticData.instance().getVariantCards().getCard("Information Booth", "UNF", "218a");
        var booth = Card.fromPaperCard(printing, player);
        booth.setCollectible(true);
        player.getZone(ZoneType.AttractionDeck).add(booth);
        var holder = addCardToZone(name, player, ZoneType.Hand);
        holder = game.getAction().moveToPlay(holder, player, null, AbilityKey.newMap());
        finish(game);
        boolean enteredTapped = holder.isTapped();
        game.copyLastState();
        var changes = new CardZoneTable(game.getLastStateBattlefield(), game.getLastStateGraveyard());
        var params = AbilityKey.newMap();
        AbilityKey.addCardZoneTableParams(params, changes);
        game.getAction().moveToGraveyard(holder, null, params);
        changes.triggerChangesZoneAll(game, null);
        finish(game);
        resolve(game);
        long opened = player.getCardsIn(ZoneType.Battlefield).stream().filter(Card::isAttraction).count();
        ordinaryRoll(game, player, 6, 6);
        int ordinaryTriggers = game.getStack().size();
        force(6);
        player.rollToVisitAttractions();
        finish(game);
        int visitTriggers = game.getStack().size();
        var decline = new PlayerControllerAi(game, player, player.getLobbyPlayer()) {
            @Override
            public boolean confirmTrigger(WrappedAbility ability) {
                return false;
            }
        };
        player.runWithController(() -> resolve(game), decline);
        var returned = player.getCardsIn(ZoneType.Battlefield).stream().filter(c -> c.getName().equals(name)).findFirst();
        System.out.printf("TRACE dice|lifetime-pass|%b|%d|%d|%d%n", enteredTapped, opened, ordinaryTriggers, visitTriggers);
        System.out.printf("DIVERGENCE dice|lifetime-decline|%b%n", returned.map(Card::isTapped).orElse(false));
    }

    public static void main(String[] args) {
        var trace = new DiceTrace();
        trace.initializeModel();
        for (int face : new int[]{6, 16, 20}) trace.contact(face);
        trace.several();
        trace.advantage();
        trace.thirdKept();
        trace.naturalTwenty();
        trace.car();
        trace.ward();
        trace.deeKay();
        trace.brazenDwarf();
        trace.lifetimePass();
        for (int face : new int[]{6, 16, 20}) trace.herald(face);
        trace.vegetation();
        trace.groundPounder();
        trace.investigator(6);
        trace.investigator(16);
        trace.luck(7, false);
        trace.luck(8, false);
        trace.luck(8, true);
        for (String mode : List.of("direct", "floating", "spare", "petal", "filter")) trace.house(mode);
    }
}
