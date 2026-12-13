package forge.ai.simulation;

import forge.StaticData;
import forge.ai.ComputerUtil;
import forge.ai.ComputerUtilMana;
import forge.ai.PlayerControllerAi;
import forge.game.Game;
import forge.game.GameEntity;
import forge.game.ability.AbilityKey;
import forge.game.ability.ApiType;
import forge.game.card.Card;
import forge.game.card.CardCollection;
import forge.game.card.CardZoneTable;
import forge.game.card.CounterEnumType;
import forge.game.card.sticker.AppliedSticker;
import forge.game.card.sticker.Sticker;
import forge.game.card.sticker.StickerSheet;
import forge.game.card.sticker.StickerKind;
import forge.game.combat.Combat;
import forge.game.combat.CombatUtil;
import forge.game.cost.Cost;
import forge.game.cost.CostPayment;
import forge.ai.AiCostDecision;
import forge.game.phase.PhaseType;
import forge.game.player.Player;
import forge.game.player.DelayedReveal;
import forge.game.spellability.AbilitySub;
import forge.game.spellability.SpellAbility;
import forge.game.trigger.TriggerType;
import forge.game.trigger.WrappedAbility;
import forge.game.zone.ZoneType;
import forge.util.collect.FCollectionView;

import java.nio.file.Files;
import java.nio.file.Path;
import java.util.ArrayList;
import java.util.List;
import java.util.Map;

/** Compare granted mana, triggered abilities, and repeated instances of prowess. */
public final class StickerGrantTrace extends SimulationTest {
    private static void prepare(Game game, Player player, PhaseType phase) {
        game.getPhaseHandler().devModeSet(phase, player);
        for (Player p : game.getPlayers()) {
            p.setTeam(p == player ? 1 : 0);
        }
        finish(game);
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

    private static void place(Game game, Player player, Card recipient, String sheet, String slot) {
        var paper = StaticData.instance().getVariantCards().getCard(sheet);
        var source = Card.fromPaperCard(paper, player);
        player.getZone(ZoneType.StickerSheets).add(source);
        var sticker = StickerSheet.getStickers(source).stream()
                .filter(s -> s.getSlot().equals(slot)).findFirst().orElseThrow();
        recipient.addSticker(new AppliedSticker(sticker, game.getNextTimestamp()));
    }

    private static void attackState(
            Game game, Player player, Card source, Card other, String sheet, String step) {
        long tokens = player.getCardsIn(ZoneType.Battlefield).stream().filter(Card::isToken).count();
        System.out.printf("TRACE sticker-grant|attack|%s|%s|%d/%d|%d/%d|%d|%d|%d|%d|%d|%d%n",
                sheet, step, source.getNetPower(), source.getNetToughness(),
                other.getNetPower(), other.getNetToughness(), player.getLife(),
                player.getCounters(CounterEnumType.TICKET), player.getCardsIn(ZoneType.Hand).size(),
                tokens, player.getScryThisTurn(), game.getStack().size());
    }

    private void attack(String sheet, String slot) {
        var game = initAndCreateGame();
        var player = game.getPlayers().get(1);
        var opponent = game.getPlayers().get(0);
        var source = addCard("Grizzly Bears", player);
        var other = addCard("Grizzly Bears", player);
        addCardToZone("Forest", player, ZoneType.Library);
        addCardToZone("Island", player, ZoneType.Library);
        if (sheet.equals("Carnival Elephant Meteor")) {
            source.setCounters(CounterEnumType.P1P1, 1);
        }
        place(game, player, source, sheet, slot);
        prepare(game, player, PhaseType.COMBAT_DECLARE_ATTACKERS);
        var combat = new Combat(player);
        game.getPhaseHandler().setCombat(combat);
        attackState(game, player, source, other, sheet, "before");
        combat.addAttacker(source, opponent);
        source.setTapped(true);
        CombatUtil.checkDeclaredAttacker(game, source, combat, true);
        finish(game);
        attackState(game, player, source, other, sheet, "queued");
        resolve(game);
        attackState(game, player, source, other, sheet, "resolved");
    }

    private static String observedZone(Player owner, String target) {
        if (target.equals("-")) {
            return "-";
        }
        for (ZoneType zone : new ZoneType[]{ZoneType.Battlefield, ZoneType.Graveyard, ZoneType.Hand}) {
            for (Card card : owner.getCardsIn(zone)) {
                if (card.getName().equals(target)) {
                    return zone == ZoneType.Battlefield && card.isCreature()
                            ? zone.name() + "/" + card.getNetPower()
                            : zone.name();
                }
            }
        }
        throw new AssertionError("Missing watched card " + target);
    }

    private static void departureState(Game game, Player player, Player opponent,
            Player owner, String target, String sheet, String slot, String step) {
        long tokens = player.getCardsIn(ZoneType.Battlefield).stream().filter(Card::isToken).count();
        System.out.printf("TRACE sticker-grant|departure|%s|%s|%s|%d|%d|%d|%d|%d|%d|%s|%d%n",
                sheet, slot, step, player.getLife(), opponent.getLife(),
                player.getCounters(CounterEnumType.TICKET), player.getCardsIn(ZoneType.Hand).size(),
                opponent.getCardsIn(ZoneType.Hand).size(), tokens, observedZone(owner, target),
                game.getStack().size());
    }

    private void departure(String sheet, String slot, ZoneType destination, String target, String setup) {
        var game = initAndCreateGame();
        var player = game.getPlayers().get(1);
        var opponent = game.getPlayers().get(0);
        var source = addCard("Grizzly Bears", player);
        addCardToZone("Forest", player, ZoneType.Library);
        addCardToZone("Island", player, ZoneType.Library);
        addCardToZone("Forest", opponent, ZoneType.Hand);
        Player owner = opponent;
        switch (setup) {
            case "ally" -> {
                source.setCounters(CounterEnumType.P1P1, 2);
                addCard(target, player);
                owner = player;
            }
            case "enemy" -> addCard(target, opponent);
            case "graveyard" -> {
                addCardToZone(target, player, ZoneType.Graveyard);
                addCardToZone("Forest", player, ZoneType.Graveyard);
                addCardToZone("Runeclaw Bear", player, ZoneType.Graveyard);
                owner = player;
            }
            default -> {}
        }
        place(game, player, source, sheet, slot);
        prepare(game, player, PhaseType.MAIN1);
        departureState(game, player, opponent, owner, target, sheet, slot, "before");
        game.copyLastState();
        var changes = new CardZoneTable(game.getLastStateBattlefield(), game.getLastStateGraveyard());
        var params = AbilityKey.newMap();
        AbilityKey.addCardZoneTableParams(params, changes);
        game.getAction().moveTo(destination, source, null, params);
        changes.triggerChangesZoneAll(game, null);
        finish(game);
        departureState(game, player, opponent, owner, target, sheet, slot, "queued");
        resolve(game);
        departureState(game, player, opponent, owner, target, sheet, slot, "resolved");
    }

    private static void activationState(Game game, Player player, Card source, Card target,
            String sheet, String slot, String step) {
        var battlefield = player.getCardsIn(ZoneType.Battlefield);
        String own = battlefield.contains(source)
                ? String.format("%d/%d,%b,%b", source.getNetPower(), source.getNetToughness(),
                        source.isTapped(), source.isMonstrous())
                : "-";
        long tappedLands = battlefield.stream().filter(c -> c.isLand() && c.isTapped()).count();
        System.out.printf("TRACE sticker-grant|activation|%s|%s|%s|%s|%d/%d,%b,%b|%d|%d|%d|%d|%d%n",
                sheet, slot, step, own, target.getNetPower(), target.getNetToughness(),
                target.hasKeyword("Flying"), target.getType().hasSubtype("Dragon"), tappedLands,
                player.getCardsIn(ZoneType.Hand).size(), player.getCardsIn(ZoneType.Graveyard).size(),
                player.getCardsIn(ZoneType.Library).size(), game.getStack().size());
    }

    private void activation(String sheet, String slot, boolean targeted) {
        var game = initAndCreateGame();
        var player = game.getPlayers().get(1);
        var source = addCard("Horned Turtle", player);
        var target = addCard("Runeclaw Bear", player);
        for (int i = 0; i < 3; i++) {
            addCard("Forest", player);
        }
        addCardToZone("Forest", player, ZoneType.Library);
        addCardToZone("Island", player, ZoneType.Library);
        place(game, player, source, sheet, slot);
        source.setSickness(false);
        prepare(game, player, PhaseType.MAIN1);
        activationState(game, player, source, target, sheet, slot, "before");
        var ability = source.getSpellAbilities().stream().filter(SpellAbility::isActivatedAbility)
                .findFirst().orElseThrow();
        ability.setActivatingPlayer(player);
        if (!((PlayerControllerAi) player.getController()).playWithRollback(
                ability, targeted ? sa -> sa.getTargets().add(target) : null)) {
            throw new AssertionError("Could not activate sticker on " + sheet);
        }
        finish(game);
        activationState(game, player, source, target, sheet, slot, "paid");
        resolve(game);
        activationState(game, player, source, target, sheet, slot, "resolved");
    }

    private static void combatHitState(Game game, Player player, Player opponent, long allyVisit,
            String sheet, String slot, String step) {
        var battlefield = player.getCardsIn(ZoneType.Battlefield);
        boolean returned = battlefield.stream().anyMatch(card ->
                card.getName().equals("Llanowar Visionary") && card.getGameTimestamp() != allyVisit);
        long tokens = battlefield.stream().filter(Card::isToken).count();
        System.out.printf("TRACE sticker-grant|combat-hit|%s|%s|%s|%d|%d|%d|%d|%d|%d|%d|%b|%d%n",
                sheet, slot, step, player.getLife(), opponent.getLife(),
                player.getCardsIn(ZoneType.Hand).size(), player.getCardsIn(ZoneType.Library).size(),
                opponent.getCardsIn(ZoneType.Library).size(), opponent.getCardsIn(ZoneType.Graveyard).size(),
                tokens, returned, game.getStack().size());
    }

    private void combatHit(String sheet, String slot) {
        var game = initAndCreateGame();
        var player = game.getPlayers().get(1);
        var opponent = game.getPlayers().get(0);
        var source = addCard("Grizzly Bears", player);
        var ally = addCard("Llanowar Visionary", player);
        for (int i = 0; i < 6; i++) {
            addCardToZone("Forest", player, ZoneType.Library);
        }
        for (int i = 0; i < 8; i++) {
            addCardToZone("Forest", opponent, ZoneType.Library);
        }
        source.setCounters(CounterEnumType.P1P1, 1);
        place(game, player, source, sheet, slot);
        prepare(game, player, PhaseType.COMBAT_DECLARE_ATTACKERS);
        long allyVisit = ally.getGameTimestamp();
        combatHitState(game, player, opponent, allyVisit, sheet, slot, "before");
        dealUnblockedDamage(game, player, opponent, source);
        combatHitState(game, player, opponent, allyVisit, sheet, slot, "queued");
        resolve(game);
        combatHitState(game, player, opponent, allyVisit, sheet, slot, "resolved");
    }

    private static void dealUnblockedDamage(Game game, Player player, Player opponent, Card source) {
        var combat = new Combat(player);
        game.getPhaseHandler().setCombat(combat);
        combat.addAttacker(source, opponent);
        source.setTapped(true);
        combat.setBlocked(source, false);
        combat.orderBlockersForDamageAssignment();
        combat.orderAttackersForDamageAssignment();
        boolean firstStrike = source.hasKeyword("First Strike");
        game.getPhaseHandler().devModeSet(firstStrike
                ? PhaseType.COMBAT_FIRST_STRIKE_DAMAGE : PhaseType.COMBAT_DAMAGE, player, false);
        combat.assignCombatDamage(firstStrike);
        combat.dealAssignedDamage();
        finish(game);
    }

    private static void printedHitState(Game game, Player player, Player opponent, Card source, String step) {
        System.out.printf("TRACE sticker-grant|printed-combat-hit|%s|%s|%d|%d|%d|%d|%d|%d|%d%n",
                source.getName(), step, opponent.getLife(),
                player.getCardsIn(ZoneType.Hand).size(), opponent.getCardsIn(ZoneType.Hand).size(),
                opponent.getCardsIn(ZoneType.Library).size(), opponent.getCardsIn(ZoneType.Graveyard).size(),
                source.getCounters(CounterEnumType.P1P1), game.getStack().size());
    }

    private void printedCombatHit(String name) {
        var game = initAndCreateGame();
        var player = game.getPlayers().get(1);
        var opponent = game.getPlayers().get(0);
        var source = addCard(name, player);
        for (int i = 0; i < 6; i++) {
            addCardToZone("Forest", player, ZoneType.Library);
        }
        for (int i = 0; i < 8; i++) {
            addCardToZone("Forest", opponent, ZoneType.Library);
        }
        addCardToZone("Forest", opponent, ZoneType.Hand);
        addCardToZone("Mountain", opponent, ZoneType.Hand);
        source.setCounters(CounterEnumType.P1P1, 1);
        prepare(game, player, PhaseType.COMBAT_DECLARE_ATTACKERS);
        printedHitState(game, player, opponent, source, "before");
        dealUnblockedDamage(game, player, opponent, source);
        printedHitState(game, player, opponent, source, "queued");
        resolve(game);
        printedHitState(game, player, opponent, source, "resolved");
    }

    private void mana(String sheet, String color, String spell) {
        var game = initAndCreateGame();
        var player = game.getPlayers().get(1);
        var source = addCard("Grizzly Bears", player);
        var hand = addCardToZone(spell, player, ZoneType.Hand);
        place(game, player, source, sheet, "STK7");
        source.setSickness(false);
        prepare(game, player, PhaseType.MAIN1);
        var mana = source.getManaAbilities().get(0);
        mana.setActivatingPlayer(player);
        if (!color.equals("C")) {
            mana.getManaPart().setExpressChoice(color);
        }
        if (!ComputerUtil.playNoStack(player, mana, game, false)) {
            throw new AssertionError("Could not activate sticker mana on " + sheet);
        }
        int unrestricted = 0, restricted = 0;
        for (var unit : player.getManaPool()) {
            if (unit.isRestricted()) restricted++; else unrestricted++;
        }
        var spellAbility = hand.getFirstSpellAbility();
        spellAbility.setActivatingPlayer(player);
        boolean paid = ComputerUtilMana.canPayManaCost(spellAbility, player, 0, false);
        if (paid && !((PlayerControllerAi) player.getController()).playWithRollback(spellAbility, null)) {
            throw new AssertionError("Could not spend sticker mana on " + spell);
        }
        System.out.printf("TRACE sticker-grant|mana|%s|%s|%d|%d|%b%n",
                sheet, spell, unrestricted, restricted, paid);
    }

    private void prowess() {
        var game = initAndCreateGame();
        var player = game.getPlayers().get(1);
        var opponent = game.getPlayers().get(0);
        var source = addCard("Grizzly Bears", player);
        addCard("Mountain", player);
        var shock = addCardToZone("Shock", player, ZoneType.Hand).getFirstSpellAbility();
        place(game, player, source, "Cursed Firebreathing Yogurt", "STK7");
        prepare(game, player, PhaseType.MAIN1);
        shock.setActivatingPlayer(player);
        if (!((PlayerControllerAi) player.getController()).playWithRollback(
                shock, ability -> ability.getTargets().add(opponent))) {
            throw new AssertionError("Could not cast Shock");
        }
        finish(game);
        while (true) {
            System.out.printf("TRACE sticker-grant|prowess|%d|%d|%d%n",
                    game.getStack().size(), source.getNetPower(), opponent.getLife());
            if (game.getStack().isEmpty()) break;
            game.getStack().resolveStack();
            finish(game);
        }
    }

    private void printedTicketAbilities() {
        var park = initAndCreateGame();
        var keeper = park.getPlayers().get(1);
        addCard("Park Bleater", keeper);
        addCard("Forest", keeper);
        addCard("Plains", keeper);
        var bears = addCardToZone("Grizzly Bears", keeper, ZoneType.Hand);
        prepare(park, keeper, PhaseType.MAIN1);
        play(keeper, bears.getFirstSpellAbility());
        resolve(park);
        System.out.printf("TRACE sticker-grant|park-entry|%d|%d%n",
                keeper.getCounters(CounterEnumType.TICKET), park.getStack().size());

        var tusk = initAndCreateGame();
        var owner = tusk.getPlayers().get(1);
        var host = addCard("Tusk and Whiskers", owner);
        var bear = addCard("Grizzly Bears", owner);
        for (String land : new String[]{"Forest", "Plains", "Plains", "Forest"}) addCard(land, owner);
        host.setSickness(false);
        prepare(tusk, owner, PhaseType.MAIN1);
        play(owner, host.getSpellAbilities().stream().filter(a -> a.getApi() == ApiType.PutCounter)
                .findFirst().orElseThrow());
        resolve(tusk);
        System.out.printf("TRACE sticker-grant|tusk-tickets|%d|%d%n",
                owner.getCounters(CounterEnumType.TICKET), tusk.getStack().size());

        place(tusk, owner, bear, "Ancestral Hot Dog Minotaur", "STK8");
        var event = AbilityKey.newMap();
        event.put(AbilityKey.Card, bear);
        event.put(AbilityKey.Player, owner);
        event.put(AbilityKey.StickerKind, StickerKind.ABILITY);
        tusk.getTriggerHandler().runTrigger(TriggerType.StickerPlaced, event, false);
        finish(tusk);
        System.out.printf("TRACE sticker-grant|tusk-queued|%d|%d%n",
                bear.getCounters(CounterEnumType.P1P1), tusk.getStack().size());
        tusk.getAction().moveToHand(host, null);
        resolve(tusk);
        System.out.printf("TRACE sticker-grant|tusk-resolved|%d|%d%n",
                bear.getCounters(CounterEnumType.P1P1), tusk.getStack().size());

        var studio = initAndCreateGame();
        var artist = studio.getPlayers().get(1);
        var roxi = addCard("Roxi, Publicist to the Stars", artist);
        var subject = addCard("Grizzly Bears", artist);
        prepare(studio, artist, PhaseType.MAIN1);
        place(studio, artist, subject, "Ancestral Hot Dog Minotaur", "STK4");
        place(studio, artist, subject, "Ancestral Hot Dog Minotaur", "STK5");
        finish(studio);
        System.out.printf("TRACE sticker-grant|roxi|battlefield|%d%n", roxi.getNetPower());
        var dead = studio.getAction().moveTo(ZoneType.Graveyard, subject, null, null);
        finish(studio);
        System.out.printf("TRACE sticker-grant|roxi|graveyard|%d%n", roxi.getNetPower());
        studio.getAction().moveTo(ZoneType.Exile, dead, null, null);
        finish(studio);
        System.out.printf("TRACE sticker-grant|roxi|exile|%d%n", roxi.getNetPower());
    }

    private static void play(Player player, SpellAbility ability, Card... targets) {
        ability.setActivatingPlayer(player);
        if (!((PlayerControllerAi) player.getController()).playWithRollback(ability, a -> {
            for (var target : targets) a.getTargets().add(target);
        })) {
            throw new AssertionError("Could not pay " + ability);
        }
        finish(player.getGame());
    }

    private static void resolveNameSticker(Game game, Player player, boolean accept, Card... targets) {
        giveNameStickerSheet(player);
        player.runWithController(() -> {
            game.getStack().resolveStack();
            finish(game);
        }, new PlayerControllerAi(game, player, player.getLobbyPlayer()) {
            @Override
            public Sticker chooseSticker(List<Sticker> options, Card target, SpellAbility ability, boolean optional) {
                return accept ? options.stream().filter(s -> s.getSlot().equals("STK1")).findFirst().orElseThrow() : null;
            }

            @Override
            public void orderAndPlaySimultaneousSa(List<SpellAbility> abilities) {
                for (var ability : abilities) {
                    if (ability.getApi() == ApiType.Pump || ability.getApi() == ApiType.Fight) {
                        ability.resetTargets();
                        for (var target : targets) {
                            if (!ability.canTarget(target)) throw new AssertionError("Illegal reflexive target " + target);
                            ability.getTargets().add(target);
                        }
                        if (!ComputerUtil.playStack(ability, player, game)) throw new AssertionError("Could not announce reflexive trigger");
                    } else {
                        super.orderAndPlaySimultaneousSa(List.of(ability));
                    }
                }
            }
        });
    }

    private static void giveNameStickerSheet(Player player) {
        String sheetName = "Ancestral Hot Dog Minotaur";
        var sheet = Card.fromPaperCard(StaticData.instance().getVariantCards().getCard(sheetName), player);
        player.getZone(ZoneType.StickerSheets).add(sheet);
    }

    private static void moveWithZoneTriggers(Game game, Card source, ZoneType destination) {
        game.copyLastState();
        var changes = new CardZoneTable(game.getLastStateBattlefield(), game.getLastStateGraveyard());
        var params = AbilityKey.newMap();
        AbilityKey.addCardZoneTableParams(params, changes);
        game.getAction().moveTo(destination, source, null, params);
        changes.triggerChangesZoneAll(game, null);
        finish(game);
    }

    private static long stickerCount(Player player) {
        return player.getCardsIn(ZoneType.Battlefield).stream().mapToLong(card -> card.getStickers().size()).sum();
    }

    private void pinata(String branch) {
        var game = initAndCreateGame();
        var player = game.getPlayers().get(1);
        var pinata = addCard("Robo-Piñata", player);
        addCard("Grizzly Bears", player);
        giveNameStickerSheet(player);
        prepare(game, player, PhaseType.MAIN1);
        if (branch.equals("bounced")) {
            moveWithZoneTriggers(game, pinata, ZoneType.Hand);
            System.out.printf("TRACE sticker-grant|pinata|bounced|%d%n", game.getStack().size());
            return;
        }
        var intended = branch.equals("tickets") ? ApiType.PutCounter : ApiType.PutSticker;
        player.runWithController(() -> {
            moveWithZoneTriggers(game, pinata, ZoneType.Graveyard);
            if (game.getStack().size() != 1 || player.getCounters(CounterEnumType.TICKET) != 0) {
                throw new AssertionError("Expected an unresolved modal death trigger");
            }
            resolve(game);
        }, new PlayerControllerAi(game, player, player.getLobbyPlayer()) {
            @Override
            public List<AbilitySub> chooseModeForAbility(SpellAbility sa, List<AbilitySub> options, int min, int num, boolean repeat) {
                return new ArrayList<>(List.of(options.stream().filter(mode -> mode.getApi() == intended).findFirst().orElseThrow()));
            }

            @Override
            public Sticker chooseSticker(List<Sticker> options, Card target, SpellAbility ability, boolean optional) {
                return options.stream().filter(sticker -> sticker.getSlot().equals("STK1")).findFirst().orElseThrow();
            }
        });
        System.out.printf("TRACE sticker-grant|pinata|%s|%d|%d|%d%n", branch,
                player.getCounters(CounterEnumType.TICKET), stickerCount(player), game.getStack().size());
    }

    private void doneForDay(String name, ApiType choice, String remove, List<String> types) {
        var game = initAndCreateGame();
        var player = game.getPlayers().get(1);
        addCard("Done for the Day", player);
        for (String card : types) addCard(card, player);
        giveNameStickerSheet(player);
        prepare(game, player, PhaseType.MAIN2);
        if (!game.getPhaseHandler().devAdvanceToPhase(PhaseType.END_OF_TURN, () -> finish(game))) {
            throw new AssertionError("Could not enter end step");
        }
        finish(game);
        int initialStack = game.getStack().size();
        if (remove != null) {
            var leaving = player.getCardsIn(ZoneType.Battlefield).stream().filter(c -> c.getName().equals(remove)).findFirst().orElseThrow();
            moveWithZoneTriggers(game, leaving, ZoneType.Hand);
        }
        player.runWithController(() -> resolve(game), new PlayerControllerAi(game, player, player.getLobbyPlayer()) {
            @Override
            public List<SpellAbility> chooseSpellAbilitiesForEffect(List<SpellAbility> options, SpellAbility sa,
                    String title, int count, Map<String, Object> params) {
                if (choice == null) return super.chooseSpellAbilitiesForEffect(options, sa, title, count, params);
                return List.of(options.stream().filter(option -> option.getApi() == choice).findFirst().orElseThrow());
            }

            @Override
            public Sticker chooseSticker(List<Sticker> options, Card target, SpellAbility ability, boolean optional) {
                return options.stream().filter(sticker -> sticker.getSlot().equals("STK1")).findFirst().orElseThrow();
            }
        });
        long tokens = player.getCardsIn(ZoneType.Battlefield).stream().filter(c -> c.isToken() && c.getType().hasSubtype("Treasure")).count();
        System.out.printf("TRACE sticker-grant|done-for-day|%s|%d|%d|%d|%d%n", name, initialStack,
                player.getCounters(CounterEnumType.TICKET), tokens, stickerCount(player));
    }

    private void wolfSticker(boolean accept) {
        var game = initAndCreateGame();
        var player = game.getPlayers().get(1);
        var opponent = game.getPlayers().get(0);
        var memnite = addCard("Memnite", opponent);
        var lions = addCard("Savannah Lions", opponent);
        addCard("Spark Elemental", opponent);
        for (int i = 0; i < 4; i++) addCard("Swamp", player);
        var spell = addCardToZone("Wolf in _____ Clothing", player, ZoneType.Hand);
        prepare(game, player, PhaseType.MAIN1);
        play(player, spell.getFirstSpellAbility());
        game.getStack().resolveStack();
        finish(game);
        var wolf = player.getCardsIn(ZoneType.Battlefield).stream().filter(Card::isCreature).findFirst().orElseThrow();
        resolveNameSticker(game, player, accept, memnite, lions);
        if (!accept) {
            System.out.printf("TRACE sticker-grant|wolf|declined|%d%n", game.getStack().size());
            return;
        }
        System.out.printf("TRACE sticker-grant|wolf|announced|%d%n", game.getStack().size());
        game.getAction().moveToHand(memnite, null);
        resolve(game);
        System.out.printf("TRACE sticker-grant|wolf|resolved|%d|%d|%d%n",
                opponent.getCardsIn(ZoneType.Battlefield).size(), opponent.getCardsIn(ZoneType.Graveyard).size(), opponent.getCardsIn(ZoneType.Hand).size());
        place(game, player, wolf, "Ancestral Hot Dog Minotaur", "STK2");
        finish(game);
        System.out.printf("TRACE sticker-grant|wolf|later-sticker|%d%n", game.getStack().size());
    }

    private void fightSticker(boolean removeAura) {
        var game = initAndCreateGame();
        var player = game.getPlayers().get(1);
        var opponent = game.getPlayers().get(0);
        var bear = addCard("Grizzly Bears", player);
        var other = addCard("Grizzly Bears", opponent);
        addCard("Forest", player);
        addCard("Forest", player);
        var spell = addCardToZone("Fight the _____ Fight", player, ZoneType.Hand);
        prepare(game, player, PhaseType.MAIN1);
        play(player, spell.getFirstSpellAbility(), bear);
        game.getStack().resolveStack();
        finish(game);
        var aura = player.getCardsIn(ZoneType.Battlefield).stream().filter(Card::isEnchantment).findFirst().orElseThrow();
        resolveNameSticker(game, player, true, other);
        if (removeAura) {
            game.getAction().moveToHand(aura, null);
            resolve(game);
            System.out.printf("TRACE sticker-grant|fight|aura-removed|%d|%d%n",
                    player.getCardsIn(ZoneType.Battlefield).stream().filter(Card::isCreature).count(), opponent.getCardsIn(ZoneType.Battlefield).size());
            return;
        }
        System.out.printf("TRACE sticker-grant|fight|announced|%d|%d%n", bear.getNetToughness(), game.getStack().size());
        resolve(game);
        System.out.printf("TRACE sticker-grant|fight|resolved|%d|%d%n", bear.getDamage(), opponent.getCardsIn(ZoneType.Graveyard).size());
        place(game, player, aura, "Ancestral Hot Dog Minotaur", "STK2");
        place(game, player, aura, "Ancestral Hot Dog Minotaur", "STK3");
        finish(game);
        System.out.printf("TRACE sticker-grant|fight|later-stickers|%d|%d%n", bear.getNetToughness(), game.getStack().size());
    }

    private void lastVoyage(String branch, String creature) {
        var game = initAndCreateGame();
        var player = game.getPlayers().get(1);
        boolean attach = branch.equals("attached");
        for (int i = 0; i < 4; i++) addCard("Swamp", player);
        if (creature != null) addCardToZone(creature, player, ZoneType.Graveyard);
        if (attach) {
            addCardToZone("Forest", player, ZoneType.Graveyard);
            addCardToZone("Hill Giant", game.getPlayers().get(0), ZoneType.Graveyard);
        }
        giveNameStickerSheet(player);
        var spell = addCardToZone("Last Voyage of the _____", player, ZoneType.Hand);
        prepare(game, player, PhaseType.MAIN1);
        play(player, spell.getFirstSpellAbility());
        game.getStack().resolveStack();
        finish(game);
        var voyage = player.getCardsIn(ZoneType.Battlefield).stream().filter(Card::isEnchantment).findFirst().orElseThrow();
        if (voyage.isAura()) throw new AssertionError("Expected an enchantment awaiting its trigger");
        if (branch.equals("source-left")) moveWithZoneTriggers(game, voyage, ZoneType.Hand);
        player.runWithController(() -> {
            if (branch.equals("protection")) {
                game.getStack().resolveStack();
                finish(game);
                long returned = player.getCardsIn(ZoneType.Battlefield).stream().filter(Card::isCreature).count();
                System.out.printf("DIVERGENCE sticker-grant|voyage-protection-before-sacrifice|%d|%d%n", returned, game.getStack().size());
            }
            resolve(game);
        }, new PlayerControllerAi(game, player, player.getLobbyPlayer()) {
            @Override
            public Sticker chooseSticker(List<Sticker> options, Card target, SpellAbility ability, boolean optional) {
                return attach ? options.stream().filter(s -> s.getSlot().equals("STK2")).findFirst().orElseThrow() : null;
            }

            @Override
            public Card chooseSingleCardForZoneChange(ZoneType destination, List<ZoneType> origin,
                    SpellAbility ability, CardCollection options, DelayedReveal reveal, String prompt,
                    boolean optional, Player decider) {
                if (destination == ZoneType.Battlefield && origin.contains(ZoneType.Graveyard)) {
                    return options.stream().filter(c -> c.getName().equals(creature)).findFirst().orElse(null);
                }
                return super.chooseSingleCardForZoneChange(destination, origin, ability, options, reveal, prompt, optional, decider);
            }
        });
        var battlefield = player.getCardsIn(ZoneType.Battlefield);
        long auras = battlefield.stream().filter(Card::isAura).count();
        long creatures = battlefield.stream().filter(Card::isCreature).count();
        if (!attach) {
            if (branch.equals("source-left") || branch.equals("protection")) {
                System.out.printf("DIVERGENCE sticker-grant|voyage-%s|%d|%d|%d%n", branch, auras, creatures, game.getStack().size());
            } else {
                System.out.printf("TRACE sticker-grant|voyage|%s|%d|%d|%d%n", branch, auras, creatures, game.getStack().size());
            }
            return;
        }
        var restored = battlefield.stream().filter(Card::isCreature).findFirst().orElseThrow();
        System.out.printf("TRACE sticker-grant|voyage|attached|%d|%d|%d%n", restored.getNetPower(), auras, game.getStack().size());
        moveWithZoneTriggers(game, voyage, ZoneType.Hand);
        long aurasInHand = player.getCardsIn(ZoneType.Hand).stream().filter(Card::isAura).count();
        System.out.printf("TRACE sticker-grant|voyage|aura-left|%d|%d|%d%n", restored.getNetPower(), aurasInHand, game.getStack().size());
        resolve(game);
        System.out.printf("TRACE sticker-grant|voyage|sacrificed|%d|%d|%d%n",
                player.getCardsIn(ZoneType.Battlefield).stream().filter(Card::isCreature).count(),
                player.getCardsIn(ZoneType.Graveyard).size(), game.getStack().size());
    }

    private void lineprancers(String mode, boolean menace, boolean helper) {
        var game = initAndCreateGame();
        var player = game.getPlayers().get(1);
        var opponent = game.getPlayers().get(0);
        var attacker = addCard(menace ? "Boggart Brute" : "Grizzly Bears", player);
        var blocker = addCard("Silvercoat Lion", opponent);
        if (helper) addCard("Memnite", opponent);
        for (int i = 0; i < (menace ? 4 : 6); i++) addCard("Forest", player);
        prepare(game, player, PhaseType.MAIN1);
        Card host;
        if (menace) {
            host = addCard("Lineprancers", player);
            place(game, player, attacker, "Ancestral Hot Dog Minotaur", "STK9");
            finish(game);
        } else {
            giveNameStickerSheet(player);
            var spell = addCardToZone("Lineprancers", player, ZoneType.Hand);
            play(player, spell.getFirstSpellAbility());
            game.getStack().resolveStack();
            finish(game);
            host = player.getCardsIn(ZoneType.Battlefield).stream().filter(c -> c.getName().equals("Lineprancers")).findFirst().orElseThrow();
            player.runWithController(() -> resolve(game), new PlayerControllerAi(game, player, player.getLobbyPlayer()) {
                @Override
                public Sticker chooseSticker(List<Sticker> options, Card target, SpellAbility ability, boolean optional) {
                    return options.stream().filter(s -> s.getSlot().equals("STK9")).findFirst().orElseThrow();
                }

                @Override
                public <T extends GameEntity> T chooseSingleEntityForEffect(FCollectionView<T> options, DelayedReveal reveal,
                        SpellAbility ability, String title, boolean optional, Player target, Map<String, Object> params) {
                    for (T choice : options) if (choice.equals(attacker)) return choice;
                    return super.chooseSingleEntityForEffect(options, reveal, ability, title, optional, target, params);
                }
            });
            System.out.printf("TRACE sticker-grant|lineprancers|entry|%d|%d|%d%n",
                    player.getCounters(CounterEnumType.TICKET), attacker.getNetPower(), attacker.getNetToughness());
        }
        var ability = host.getSpellAbilities().stream().filter(a -> a.getApi() == ApiType.Pump).findFirst().orElseThrow();
        ability.setActivatingPlayer(player);
        if (!((PlayerControllerAi) player.getController()).playWithRollback(ability, a -> {
            a.getTargets().add(attacker);
            a.getSubAbility().getTargets().add(blocker);
        })) throw new AssertionError("Could not activate Lineprancers");
        resolve(game);
        var combat = new Combat(player);
        game.getPhaseHandler().setCombat(combat);
        combat.addAttacker(attacker, opponent);
        boolean blank = CombatUtil.validateBlocks(combat, opponent) == null;
        if (menace) {
            System.out.printf("TRACE sticker-grant|lineprancers|menace-%s|%b%n", mode, blank);
        } else {
            combat.addBlocker(attacker, blocker);
            System.out.printf("TRACE sticker-grant|lineprancers|block-choice|%b|%b%n", blank, CombatUtil.validateBlocks(combat, opponent) == null);
        }
    }

    private void wardSticker(boolean pay) {
        Game game = initAndCreateGame();
        Player player = game.getPlayers().get(1), other = game.getPlayers().get(0);
        Card bear = addCard("Grizzly Bears", other);
        for (int i = 0; i < 3; i++) addCard("Mountain", player);
        place(game, other, bear, "Squishy Sphinx Ninja", "STK7");
        prepare(game, player, PhaseType.MAIN1);
        player.dangerouslySetController(new PlayerControllerAi(game, player, player.getLobbyPlayer()) {
            @Override
            public boolean payCostToPreventEffect(Cost cost, SpellAbility sa, boolean alreadyPaid,
                    FCollectionView<Player> allPayers) {
                return pay && new CostPayment(cost, sa).payComputerCosts(new AiCostDecision(player, sa, true));
            }
        });
        play(player, addCardToZone("Shock", player, ZoneType.Hand).getFirstSpellAbility(), bear);
        if (game.getStack().size() != 2) throw new AssertionError("Sticker ward did not trigger");
        resolve(game);
        System.out.printf("TRACE sticker-trait|ward-%b|%d%n", pay, other.getCardsIn(ZoneType.Battlefield).size());
    }

    private void heroicSticker() {
        Game game = initAndCreateGame();
        Player player = game.getPlayers().get(1);
        Card bear = addCard("Grizzly Bears", player);
        addCard("Forest", player);
        place(game, player, bear, "Weird Angel Flame", "STK7");
        prepare(game, player, PhaseType.MAIN1);
        play(player, addCardToZone("Giant Growth", player, ZoneType.Hand).getFirstSpellAbility(), bear);
        if (game.getStack().size() != 2) throw new AssertionError("Heroic did not trigger");
        resolve(game);
        System.out.printf("TRACE sticker-trait|heroic|%d%n", bear.getCounters(CounterEnumType.P1P1));
    }

    private void conditionalStickers() {
        Game threshold = initAndCreateGame();
        Player p = threshold.getPlayers().get(1);
        Card bear = addCard("Grizzly Bears", p);
        place(threshold, p, bear, "Trained Blessed Mind", "STK8");
        prepare(threshold, p, PhaseType.MAIN1);
        for (int i = 1; i <= 7; i++) {
            addCardToZone("Island", p, ZoneType.Graveyard);
            finish(threshold);
            if (i >= 6) System.out.printf("TRACE sticker-trait|threshold-%d|%d|%b%n",
                    i, bear.getNetPower(), bear.hasKeyword(forge.game.keyword.Keyword.TRAMPLE));
        }

        Game hellbent = initAndCreateGame();
        Player owner = hellbent.getPlayers().get(1);
        Card creature = addCard("Grizzly Bears", owner);
        place(hellbent, owner, creature, "Vampire Champion Fury", "STK7");
        prepare(hellbent, owner, PhaseType.MAIN1);
        System.out.printf("TRACE sticker-trait|hellbent-empty|%d%n", creature.getNetPower());
        addCardToZone("Forest", owner, ZoneType.Hand);
        finish(hellbent);
        System.out.printf("TRACE sticker-trait|hellbent-card|%d%n", creature.getNetPower());
    }

    private void entrySticker(String sheet, String slot, String enters, String result) {
        Game game = initAndCreateGame();
        Player player = game.getPlayers().get(1), other = game.getPlayers().get(0);
        Card bear = addCard("Grizzly Bears", player);
        place(game, player, bear, sheet, slot);
        prepare(game, player, PhaseType.MAIN1);
        Card entrant = game.getAction().moveToPlay(addCardToZone(enters, player, ZoneType.Hand), null, AbilityKey.newMap());
        finish(game);
        if (game.getStack().size() != 1) throw new AssertionError(sheet + " did not trigger exactly once");
        resolve(game);
        switch (result) {
            case "landfall" -> System.out.printf("TRACE sticker-trait|landfall|%d%n",
                    bear.getCounters(CounterEnumType.P1P1));
            case "entry-pump" -> System.out.printf("TRACE sticker-trait|entry-pump|%d|%d%n",
                    bear.getNetPower(), entrant.getNetPower());
            case "entry-damage" -> System.out.printf("TRACE sticker-trait|entry-damage|%d%n", other.getLife());
            default -> throw new AssertionError(result);
        }
    }

    private void attackSticker(boolean battleCry) {
        Game game = initAndCreateGame();
        Player player = game.getPlayers().get(1), other = game.getPlayers().get(0);
        Card attacker = addCard("Grizzly Bears", player);
        Card ally = addCard("Grizzly Bears", player);
        Card bench = addCard("Grizzly Bears", player);
        place(game, player, attacker, battleCry ? "Space Fungus Snickerdoodle" : "Familiar Beeble Mascot",
                battleCry ? "STK8" : "STK7");
        prepare(game, player, PhaseType.COMBAT_DECLARE_ATTACKERS);
        var combat = new Combat(player);
        game.getPhaseHandler().setCombat(combat);
        combat.addAttacker(attacker, other);
        attacker.setTapped(true);
        if (battleCry) combat.addAttacker(ally, other);
        CombatUtil.checkDeclaredAttacker(game, attacker, combat, true);
        finish(game);
        if (game.getStack().size() != 1) throw new AssertionError("Missing attacking sticker trigger");
        resolve(game);
        if (battleCry) {
            System.out.printf("TRACE sticker-trait|battle-cry|%d|%d|%d%n",
                    attacker.getNetPower(), ally.getNetPower(), bench.getNetPower());
        } else {
            System.out.printf("TRACE sticker-trait|attack-untap|%b%n", attacker.isTapped());
        }
    }

    private void blockedSticker(boolean bushido) {
        Game game = initAndCreateGame();
        Player player = game.getPlayers().get(1), other = game.getPlayers().get(0);
        Card attacker = addCard("Grizzly Bears", player);
        Card giant = addCard("Hill Giant", other);
        Card bear = addCard("Grizzly Bears", other);
        place(game, player, attacker, bushido ? "Slimy Burrito Illusion" : "Werewolf Lightning Mage",
                bushido ? "STK7" : "STK8");
        prepare(game, player, PhaseType.COMBAT_DECLARE_BLOCKERS);
        Combat combat = new Combat(player);
        game.getPhaseHandler().setCombat(combat);
        combat.addAttacker(attacker, other);
        List<Card> blockers = List.of(giant, bear);
        for (Card blocker : blockers) combat.addBlocker(attacker, blocker);
        if (bushido) {
            var params = AbilityKey.mapFromCard(attacker);
            params.put(AbilityKey.Attacker, attacker);
            params.put(AbilityKey.Blockers, blockers);
            params.put(AbilityKey.Defender, other);
            params.put(AbilityKey.DefendingPlayer, other);
            game.getTriggerHandler().runTrigger(TriggerType.AttackerBlocked, params, false);
        } else {
            for (Card blocker : blockers) {
                var params = AbilityKey.newMap();
                params.put(AbilityKey.Attacker, attacker);
                params.put(AbilityKey.Blocker, blocker);
                game.getTriggerHandler().runTrigger(TriggerType.AttackerBlockedByCreature, params, false);
            }
        }
        finish(game);
        if (game.getStack().size() != (bushido ? 1 : 2)) throw new AssertionError("Wrong block trigger count");
        resolve(game);
        System.out.printf("TRACE sticker-trait|blocked-%b|%d|%d%n", bushido,
                attacker.getNetPower(), other.getCardsIn(ZoneType.Battlefield).size());
    }

    private void additionalTraits() {
        wardSticker(false);
        wardSticker(true);
        heroicSticker();
        conditionalStickers();
        entrySticker("Werewolf Lightning Mage", "STK7", "Forest", "landfall");
        entrySticker("Familiar Beeble Mascot", "STK8", "Grizzly Bears", "entry-pump");
        entrySticker("Geek Lotus Warrior", "STK8", "Grizzly Bears", "entry-damage");
        attackSticker(true);
        attackSticker(false);
        blockedSticker(true);
        blockedSticker(false);
    }

    private static Combat attacking(Game game, Player player, Player other, Card source, Card... allies) {
        prepare(game, player, PhaseType.COMBAT_DECLARE_ATTACKERS);
        Combat combat = new Combat(player);
        game.getPhaseHandler().setCombat(combat);
        combat.addAttacker(source, other);
        for (Card ally : allies) combat.addAttacker(ally, other);
        CombatUtil.checkDeclaredAttacker(game, source, combat, true);
        finish(game);
        return combat;
    }

    private void mentor(String scenario) {
        Game game = initAndCreateGame();
        Player player = game.getPlayers().get(1), other = game.getPlayers().get(0);
        Card host = addCard("Hill Giant", player);
        Card ally = addCard("Grizzly Bears", player);
        addCard("Forest", player);
        for (int i = 0; i < 3; i++) addCard("Swamp", player);
        place(game, player, host, "Goblin Coward Parade", "STK7");
        attacking(game, player, other, host, ally);
        if (game.getStack().size() != 1) throw new AssertionError("Mentor did not trigger");
        if (scenario.equals("equal-or-higher")) {
            play(player, addCardToZone("Giant Growth", player, ZoneType.Hand).getFirstSpellAbility(), ally);
        } else if (scenario.equals("departed")) {
            play(player, addCardToZone("Murder", player, ZoneType.Hand).getFirstSpellAbility(), host);
        }
        resolve(game);
        System.out.printf("TRACE sticker-combat|mentor-%s|%d%n", scenario, ally.getCounters(CounterEnumType.P1P1));
    }

    private void provoke(boolean accept) {
        Game game = initAndCreateGame();
        Player player = game.getPlayers().get(1), other = game.getPlayers().get(0);
        Card host = addCard("Sentinel Spider", player);
        Card blocker = addCard("Llanowar Elves", other);
        blocker.setTapped(true);
        place(game, player, host, "Squishy Sphinx Ninja", "STK8");
        player.dangerouslySetController(new PlayerControllerAi(game, player, player.getLobbyPlayer()) {
            @Override
            public boolean confirmTrigger(WrappedAbility ability) {
                return ability.getApi() == ApiType.MustBlock ? accept : super.confirmTrigger(ability);
            }

            @Override
            public void orderAndPlaySimultaneousSa(List<SpellAbility> abilities) {
                for (SpellAbility ability : abilities) {
                    if (ability.getApi() == ApiType.MustBlock) {
                        ability.resetTargets();
                        ability.getTargets().add(blocker);
                        ComputerUtil.playStack(ability, player, game);
                    } else {
                        super.orderAndPlaySimultaneousSa(List.of(ability));
                    }
                }
            }
        });
        Combat combat = attacking(game, player, other, host);
        resolve(game);
        System.out.printf("TRACE sticker-combat|provoke-%b|%b|%b%n", accept, blocker.isTapped(),
                CombatUtil.validateBlocks(combat, other) == null);
    }

    private void bolster() {
        Game game = initAndCreateGame();
        Player player = game.getPlayers().get(1), other = game.getPlayers().get(0);
        Card host = addCard("Grizzly Bears", player);
        Card elves = addCard("Llanowar Elves", player);
        Card lions = addCard("Savannah Lions", player);
        place(game, player, host, "Unsanctioned Ancient Juggler", "STK7");
        player.dangerouslySetController(new PlayerControllerAi(game, player, player.getLobbyPlayer()) {
            @Override
            public <T extends GameEntity> T chooseSingleEntityForEffect(FCollectionView<T> options,
                    DelayedReveal reveal, SpellAbility ability, String title, boolean optional,
                    Player target, Map<String, Object> params) {
                if (options.size() != 2 || !options.contains(elves) || !options.contains(lions)) {
                    throw new AssertionError("Unexpected bolster candidates " + options);
                }
                for (T option : options) if (option.equals(lions)) return option;
                throw new AssertionError("Savannah Lions is missing");
            }
        });
        attacking(game, player, other, host);
        resolve(game);
        System.out.printf("TRACE sticker-combat|bolster|%d|%d%n", elves.getNetToughness(), lions.getNetToughness());
    }

    private void typeCount(boolean brushwagg) {
        Game game = initAndCreateGame();
        Player player = game.getPlayers().get(1), other = game.getPlayers().get(0);
        Card host = addCard(brushwagg ? "Almighty Brushwagg" : "Ornithopter", player);
        int base = host.getNetPower();
        place(game, player, host, "Unique Charmed Pants", "STK8");
        attacking(game, player, other, host);
        resolve(game);
        System.out.printf("TRACE sticker-combat|types-%b|%d%n", brushwagg, host.getNetPower() - base);
    }

    private void mustBlock(boolean menace, int count) {
        Game game = initAndCreateGame();
        Player player = game.getPlayers().get(1), other = game.getPlayers().get(0);
        Card host = addCard(menace ? "Goblin Trailblazer" : "Hill Giant", player);
        List<Card> blockers = new ArrayList<>();
        for (int i = 0; i < count; i++) blockers.add(addCard("Savannah Lions", other));
        int base = host.getNetPower();
        place(game, player, host, "Mystic Doom Sandwich", "STK8");
        Combat combat = attacking(game, player, other, host);
        game.getPhaseHandler().devModeSet(PhaseType.COMBAT_DECLARE_BLOCKERS, player, false);
        for (Card blocker : blockers) combat.addBlocker(host, blocker);
        var params = AbilityKey.newMap();
        params.put(AbilityKey.Attacker, host);
        params.put(AbilityKey.Blockers, blockers);
        params.put(AbilityKey.Defender, other);
        params.put(AbilityKey.DefendingPlayer, other);
        game.getTriggerHandler().runTrigger(TriggerType.AttackerBlocked, params, false);
        finish(game);
        resolve(game);
        System.out.printf("TRACE sticker-combat|must-block-%b-%d|%d%n", menace, count, host.getNetPower() - base);
    }

    private void cannotBlock(boolean blink) {
        Game game = initAndCreateGame();
        Player player = game.getPlayers().get(1), other = game.getPlayers().get(0);
        Card host = addCard("Grizzly Bears", player);
        Card blocker = addCard("Grizzly Bears", other);
        addCard("Forest", player);
        addCard("Plains", other);
        place(game, player, host, "Wrinkly Monkey Shenanigans", "STK7");
        prepare(game, player, PhaseType.MAIN1);
        SpellAbility rule = host.getSpellAbilities().stream().filter(a -> a.getApi() == ApiType.Effect)
                .findFirst().orElseThrow();
        play(player, rule, blocker);
        resolve(game);
        if (blink) {
            play(other, addCardToZone("Cloudshift", other, ZoneType.Hand).getFirstSpellAbility(), blocker);
            resolve(game);
            blocker = other.getCreaturesInPlay().get(0);
        }
        attacking(game, player, other, host);
        System.out.printf("TRACE sticker-combat|blocker-blink-%b|%b%n", blink,
                CombatUtil.canBlock(host, blocker));
    }

    private static void runPhase(Game game, Player player, PhaseType phase) {
        prepare(game, player, phase);
        game.getTriggerHandler().runTrigger(TriggerType.Phase, AbilityKey.mapFromPlayer(player), false);
        finish(game);
        resolve(game);
    }

    private void morbid(boolean dies) {
        Game game = initAndCreateGame();
        Player player = game.getPlayers().get(1), other = game.getPlayers().get(0);
        Card host = addCard("Grizzly Bears", player);
        Card lion = addCard("Savannah Lions", other);
        place(game, player, host, "Wrinkly Monkey Shenanigans", "STK8");
        addCardToZone("Forest", player, ZoneType.Library);
        prepare(game, player, PhaseType.MAIN2);
        if (dies) game.getAction().moveToGraveyard(lion, null);
        runPhase(game, player, PhaseType.END_OF_TURN);
        System.out.printf("TRACE sticker-combat|morbid-%b|%d|%d%n", dies,
                host.getNetPower(), player.getCardsIn(ZoneType.Hand).size());
    }

    private void animateSticker(boolean eldrazi) {
        Game game = initAndCreateGame();
        Player player = game.getPlayers().get(1);
        Card host = addCard(eldrazi ? "Sol Ring" : "Grizzly Bears", player);
        place(game, player, host, eldrazi ? "Cool Fluffy Loxodon" : "Unglued Pea-Brained Dinosaur", "STK8");
        if (eldrazi) {
            prepare(game, player, PhaseType.MAIN1);
            game.getAction().moveToPlay(addCardToZone("Grizzly Bears", player, ZoneType.Hand), null, AbilityKey.newMap());
            finish(game);
            resolve(game);
            System.out.printf("TRACE sticker-combat|eldrazi-animate|%d|%b%n",
                    host.getNetPower(), host.getType().hasSubtype("Eldrazi"));
        } else {
            Card stone = addCard("Mind Stone", player);
            runPhase(game, player, PhaseType.COMBAT_BEGIN);
            System.out.printf("TRACE sticker-combat|artifact-animate|%d|%b%n",
                    stone.getNetPower(), stone.hasKeyword(forge.game.keyword.Keyword.FLYING));
        }
    }

    private void combatTraits() {
        for (String scenario : List.of("ordinary", "equal-or-higher", "departed")) mentor(scenario);
        for (boolean branch : List.of(false, true)) {
            provoke(branch);
            typeCount(branch);
            cannotBlock(branch);
            morbid(branch);
            animateSticker(branch);
        }
        bolster();
        mustBlock(false, 1);
        mustBlock(false, 2);
        mustBlock(true, 2);
    }

    private void manaValueProtection(String sheet, int x) {
        var game = initAndCreateGame();
        var caster = game.getPlayers().get(1);
        var defender = game.getPlayers().get(0);
        var bear = addCard("Grizzly Bears", defender);
        place(game, defender, bear, sheet, "STK8");
        prepare(game, caster, PhaseType.MAIN1);
        var spell = addCardToZone("Banefire", caster, ZoneType.Hand);
        var ability = spell.getFirstSpellAbility();
        ability.setActivatingPlayer(caster);
        ability.setXManaCostPaid(x);
        var onStack = game.getAction().moveToStack(spell, ability);
        onStack.setCastSA(ability);
        ability.setHostCard(onStack);
        System.out.printf("TRACE sticker-protection|mana-%s-%d|%b%n", sheet, x, ability.canTarget(bear));
    }

    private void sweepProtection(String sheet) {
        var game = initAndCreateGame();
        var caster = game.getPlayers().get(1);
        var defender = game.getPlayers().get(0);
        var bear = addCard("Grizzly Bears", defender);
        place(game, defender, bear, sheet, "STK8");
        addCard("Mountain", caster);
        addCard("Mountain", caster);
        prepare(game, caster, PhaseType.MAIN1);
        play(caster, addCardToZone("Pyroclasm", caster, ZoneType.Hand).getFirstSpellAbility());
        resolve(game);
        System.out.printf("TRACE sticker-protection|sweep-%s|%b%n", sheet,
                defender.getCardsIn(ZoneType.Battlefield).contains(bear) && bear.getDamage() == 0);
    }

    private void typeProtection() {
        var game = initAndCreateGame();
        var attacker = game.getPlayers().get(1);
        var defender = game.getPlayers().get(0);
        var bear = addCard("Grizzly Bears", attacker);
        var ordinary = addCard("Grizzly Bears", defender);
        var challenger = addCard("Boros Challenger", defender);
        var sorcerer = addCard("Prodigal Sorcerer", defender);
        place(game, attacker, bear, "Notorious Sliver War", "STK8");
        prepare(game, attacker, PhaseType.COMBAT_DECLARE_BLOCKERS);
        var ability = sorcerer.getSpellAbilities().stream().filter(a -> a.getApi() == ApiType.DealDamage)
                .findFirst().orElseThrow();
        ability.setActivatingPlayer(defender);
        System.out.printf("TRACE sticker-protection|types|%b|%b|%b%n",
                CombatUtil.canBlock(bear, ordinary), CombatUtil.canBlock(bear, challenger), ability.canTarget(bear));
    }

    private void metalcraftProtection() {
        var game = initAndCreateGame();
        var owner = game.getPlayers().get(1);
        var other = game.getPlayers().get(0);
        var bear = addCard("Grizzly Bears", owner);
        var axe = addCard("Bonesplitter", owner);
        var thopter = addCard("Ornithopter", owner);
        var aura = addCard("Pacifism", other);
        place(game, owner, bear, "Wild Ogre Bupkis", "STK8");
        axe.attachToEntity(bear, null);
        aura.attachToEntity(bear, null);
        prepare(game, owner, PhaseType.MAIN1);
        boolean before = axe.getAttachedTo() == bear;
        addCard("Darksteel Axe", owner);
        finish(game);
        boolean during = axe.getAttachedTo() == bear;
        boolean enchantment = aura.isInPlay();
        var spell = addCardToZone("Pacifism", other, ZoneType.Hand).getFirstSpellAbility();
        spell.setActivatingPlayer(other);
        boolean auraTarget = spell.canTarget(bear);
        game.getAction().moveTo(ZoneType.Graveyard, thopter, null, null);
        finish(game);
        axe.attachToEntity(bear, null);
        boolean after = axe.getAttachedTo() == bear;
        System.out.printf("TRACE sticker-protection|metalcraft|%b|%b|%b|%b|%b%n",
                before, during, enchantment, auraTarget, after);
    }

    private void protectionTraits() {
        for (String sheet : List.of("Squid Fire Knight", "Weird Angel Flame")) {
            for (int x : List.of(1, 2)) manaValueProtection(sheet, x);
            sweepProtection(sheet);
        }
        typeProtection();
        metalcraftProtection();
    }

    private void castSpell(Player player, String name, int x, java.util.function.Consumer<SpellAbility> target) {
        var ability = addCardToZone(name, player, ZoneType.Hand).getFirstSpellAbility();
        ability.setActivatingPlayer(player);
        if (x != 0) ability.setXManaCostPaid(x);
        if (!((PlayerControllerAi) player.getController()).playWithRollback(ability, a -> {
            if (x != 0) a.setXManaCostPaid(x);
            target.accept(a);
        })) {
            throw new AssertionError("Could not cast " + name);
        }
        finish(player.getGame());
    }

    private void drawMagecraft() {
        var game = initAndCreateGame();
        var player = game.getPlayers().get(1);
        var opponent = game.getPlayers().get(0);
        var bear = addCard("Grizzly Bears", player);
        place(game, player, bear, "Snazzy Aether Homunculus", "STK8");
        addCards("Mountain", 6, player);
        addCard("Mountain", opponent);
        for (int i = 0; i < 4; i++) addCardToZone("Island", player, ZoneType.Library);
        prepare(game, player, PhaseType.MAIN1);

        castSpell(player, "Shock", 0, a -> a.getTargets().add(opponent));
        resolve(game);
        int own = player.getCardsIn(ZoneType.Hand).size();
        castSpell(player, "Mind Stone", 0, a -> {});
        resolve(game);
        int artifact = player.getCardsIn(ZoneType.Hand).size();

        castSpell(opponent, "Shock", 0, a -> a.getTargets().add(player));
        int enemy = player.getCardsIn(ZoneType.Hand).size();
        var original = game.getStack().peekAbility();
        castSpell(player, "Reverberate", 0, a -> a.getTargets().add(original));
        game.getStack().resolveStack();
        finish(game);
        int reverberate = player.getCardsIn(ZoneType.Hand).size();
        resolve(game);
        int copy = player.getCardsIn(ZoneType.Hand).size();
        System.out.printf("TRACE sticker-cast|draw|%d|%d|%d|%d|%d%n", own, artifact, enemy, reverberate, copy);
    }

    private void stormMagecraft() {
        var game = initAndCreateGame();
        var player = game.getPlayers().get(1);
        var opponent = game.getPlayers().get(0);
        var bear = addCard("Grizzly Bears", player);
        addCard("Archmage Emeritus", player);
        var swiftspear = addCard("Monastery Swiftspear", player);
        place(game, player, bear, "Snazzy Aether Homunculus", "STK8");
        addCards("Mountain", 6, player);
        for (int i = 0; i < 8; i++) addCardToZone("Island", player, ZoneType.Library);
        prepare(game, player, PhaseType.MAIN1);
        for (int i = 0; i < 2; i++) {
            castSpell(player, "Mind Stone", 0, a -> {});
            resolve(game);
        }
        int before = swiftspear.getNetPower();
        castSpell(player, "Grapeshot", 0, a -> a.getTargets().add(opponent));
        resolve(game);
        System.out.printf("TRACE sticker-cast|storm|%d|%d|%d|%d|%d%n", before,
                swiftspear.getNetPower(), player.getCardsIn(ZoneType.Hand).size(),
                game.getStack().getSpellsCastThisTurn().size(), opponent.getLife());
    }

    private void genericCostPump() {
        var game = initAndCreateGame();
        var player = game.getPlayers().get(1);
        var opponent = game.getPlayers().get(0);
        var bear = addCard("Grizzly Bears", player);
        addCard("Goblin Electromancer", player);
        addCards("Mountain", 16, player);
        place(game, player, bear, "Misunderstood Trapeze Elf", "STK7");
        prepare(game, player, PhaseType.MAIN1);
        castSpell(player, "Hill Giant", 0, a -> {});
        resolve(game);
        int creature = bear.getNetPower();
        castSpell(player, "Lightning Strike", 0, a -> a.getTargets().add(opponent));
        resolve(game);
        int reduced = bear.getNetPower();
        castSpell(player, "Spectral Procession", 0, a -> {});
        resolve(game);
        int hybrid = bear.getNetPower();
        castSpell(player, "Banefire", 2, a -> a.getTargets().add(opponent));
        resolve(game);
        int x = bear.getNetPower();
        System.out.printf("TRACE sticker-cast|generic|%d|%d|%d|%d%n", creature, reduced, hybrid, x);
    }

    private void printedMagecraft() {
        var game = initAndCreateGame();
        var player = game.getPlayers().get(1);
        var opponent = game.getPlayers().get(0);
        var lumimancer = addCard("Clever Lumimancer", player);
        addCard("Sedgemoor Witch", player);
        addCard("Witherbloom Pledgemage", player);
        addCards("Mountain", 3, player);
        addCard("Mountain", opponent);
        prepare(game, player, PhaseType.MAIN1);
        castSpell(player, "Shock", 0, a -> a.getTargets().add(opponent));
        var spell = game.getCardsIn(ZoneType.Stack).stream().findFirst().orElseThrow();
        var original = game.getStack().getSpellMatchingHost(spell);
        castSpell(player, "Reverberate", 0, a -> a.getTargets().add(original));
        resolve(game);
        long tokens = player.getCardsIn(ZoneType.Battlefield).stream().filter(Card::isToken).count();
        int life = player.getLife();
        var pest = player.getCardsIn(ZoneType.Battlefield).stream().filter(Card::isToken).findFirst().orElseThrow();
        castSpell(opponent, "Shock", 0, a -> a.getTargets().add(pest));
        resolve(game);
        System.out.printf("TRACE sticker-cast|printed|%d|%d|%d|%d|%d%n",
                lumimancer.getNetPower(), lumimancer.getNetToughness(), tokens, life, player.getLife());
    }

    private void castTraits() {
        drawMagecraft();
        stormMagecraft();
        genericCostPump();
        printedMagecraft();
    }

    private static SpellAbility activatedSticker(Card host, ApiType api) {
        return host.getSpellAbilities().stream().filter(a -> a.getApi() == api).findFirst().orElseThrow();
    }

    private static void playWithTargets(Player player, SpellAbility ability,
                                        java.util.function.Consumer<SpellAbility> targets) {
        ability.setActivatingPlayer(player);
        if (!((PlayerControllerAi) player.getController()).playWithRollback(ability, targets)) {
            throw new AssertionError("Could not play " + ability);
        }
        finish(player.getGame());
    }

    private static boolean namedIn(Player player, ZoneType zone, String name) {
        return player.getCardsIn(zone).stream().anyMatch(card -> card.getName().equals(name));
    }

    private void graveyardExileSticker() {
        var game = initAndCreateGame();
        var player = game.getPlayers().get(1);
        var other = game.getPlayers().get(0);
        var bear = addCard("Grizzly Bears", player);
        bear.setSickness(false);
        addCard("Mountain", other);
        addCardToZone("Island", player, ZoneType.Graveyard);
        var bolt = addCardToZone("Lightning Bolt", other, ZoneType.Graveyard);
        addCardToZone("Hill Giant", other, ZoneType.Graveyard);
        place(game, player, bear, "Trained Blessed Mind", "STK7");
        prepare(game, player, PhaseType.MAIN1);
        play(player, activatedSticker(bear, ApiType.ChangeZone), bolt);
        boolean tapped = bear.isTapped();
        play(other, addCardToZone("Shock", other, ZoneType.Hand).getFirstSpellAbility(), bear);
        resolve(game);
        String exile = other.getCardsIn(ZoneType.Exile).stream().findFirst().orElseThrow().getName();
        System.out.printf("TRACE sticker-activation|exile|%b|%s|%b|%b%n", tapped, exile,
                namedIn(player, ZoneType.Graveyard, "Island"), namedIn(other, ZoneType.Graveyard, "Hill Giant"));
    }

    private void damageSticker() {
        var game = initAndCreateGame();
        var player = game.getPlayers().get(1);
        var other = game.getPlayers().get(0);
        var ring = addCard("Sol Ring", player);
        addCards("Mountain", 2, player);
        place(game, player, ring, "Cursed Firebreathing Yogurt", "STK8");
        prepare(game, player, PhaseType.MAIN1);
        playWithTargets(player, activatedSticker(ring, ApiType.DealDamage), a -> a.getTargets().add(other));
        long tapped = player.getCardsIn(ZoneType.Battlefield).stream().filter(Card::isTapped).count();
        game.getAction().moveToHand(ring, null);
        finish(game);
        resolve(game);
        System.out.printf("TRACE sticker-activation|damage|%d|%d%n", tapped, other.getLife());
    }

    private void divideDamageSticker(boolean blink) {
        var game = initAndCreateGame();
        var player = game.getPlayers().get(1);
        var other = game.getPlayers().get(0);
        var giant = addCard("Hill Giant", player);
        addCards("Mountain", 2, player);
        var lion = addCard("Savannah Lions", other);
        var bear = addCard("Grizzly Bears", other);
        addCard("Plains", other);
        place(game, player, giant, "Vampire Champion Fury", "STK8");
        prepare(game, player, PhaseType.MAIN1);
        playWithTargets(player, activatedSticker(giant, ApiType.DealDamage), a -> {
            a.getTargets().add(lion);
            a.addDividedAllocation(lion, 1);
            a.getTargets().add(bear);
            a.addDividedAllocation(bear, 2);
        });
        boolean hostDead = namedIn(player, ZoneType.Graveyard, "Hill Giant");
        if (blink) play(other, addCardToZone("Cloudshift", other, ZoneType.Hand).getFirstSpellAbility(), bear);
        resolve(game);
        System.out.printf("TRACE sticker-activation|division-%b|%b|%b|%b%n", blink, hostDead,
                namedIn(other, ZoneType.Graveyard, "Savannah Lions"), namedIn(other, ZoneType.Graveyard, "Grizzly Bears"));
    }

    private void permitGraveyardCastSticker() {
        var game = initAndCreateGame();
        var player = game.getPlayers().get(1);
        var other = game.getPlayers().get(0);
        var bear = addCard("Grizzly Bears", player);
        addCard("Mountain", player);
        var spell = addCardToZone("Lightning Bolt", player, ZoneType.Graveyard);
        var unchosen = addCardToZone("Hill Giant", player, ZoneType.Graveyard);
        place(game, player, bear, "Elemental Time Flamingo", "STK7");
        prepare(game, player, PhaseType.MAIN1);
        play(player, activatedSticker(bear, ApiType.Effect), spell);
        boolean hostExiled = namedIn(player, ZoneType.Exile, "Grizzly Bears");
        resolve(game);
        boolean allowed = !spell.mayPlay(player).isEmpty();
        boolean otherAllowed = !unchosen.mayPlay(player).isEmpty();
        var cast = spell.getAllPossibleAbilities(player, true).stream().filter(SpellAbility::isSpell).findFirst().orElseThrow();
        playWithTargets(player, cast, a -> a.getTargets().add(other));
        resolve(game);
        var returned = player.getCardsIn(ZoneType.Graveyard).stream().filter(c -> c.getName().equals("Lightning Bolt")).findFirst().orElseThrow();
        System.out.printf("TRACE sticker-activation|cast|%b|%b|%b|%d|%b%n", hostExiled, allowed,
                otherAllowed, other.getLife(), !returned.mayPlay(player).isEmpty());
    }

    private void activationTraits() {
        graveyardExileSticker();
        damageSticker();
        divideDamageSticker(false);
        divideDamageSticker(true);
        permitGraveyardCastSticker();
        chooseDieSticker();
    }

    private void chooseDieSticker() {
        var game = initAndCreateGame();
        var player = game.getPlayers().get(1);
        var other = game.getPlayers().get(0);
        var ring = addCard("Sol Ring", player);
        addCard("Pixie Guide", other);
        for (Player p : List.of(player, other)) {
            addCards("Island", 8, p);
            for (int i = 0; i < 6; i++) addCardToZone("Island", p, ZoneType.Library);
        }
        place(game, player, ring, "Squid Fire Knight", "STK7");
        prepare(game, player, PhaseType.MAIN1);
        playWithTargets(player, activatedSticker(ring, ApiType.Effect), a -> a.getTargets().add(other));
        boolean tapped = ring.isTapped();
        game.getAction().moveToHand(ring, null);
        finish(game);
        resolve(game);

        var options = new ArrayList<List<Integer>>();
        var chooser = new PlayerControllerAi(game, player, player.getLobbyPlayer()) {
            @Override
            public Integer chooseRollToIgnore(List<Integer> rolls) {
                options.add(List.copyOf(rolls));
                return rolls.getLast();
            }
        };
        castSpell(player, "Contact Other Plane", 0, a -> {});
        player.runWithController(() -> resolve(game), chooser);
        int choicesAfterOwnRoll = options.size();
        castSpell(other, "Contact Other Plane", 0, a -> {});
        player.runWithController(() -> resolve(game), chooser);
        boolean keptLowest = other.getDiceRollsThisTurn().equals(List.of(options.getFirst().getFirst()));
        castSpell(other, "Contact Other Plane", 0, a -> {});
        player.runWithController(() -> resolve(game), chooser);
        System.out.printf("TRACE sticker-activation|dice|%b|%d|%d|%b|%d|%d%n", tapped,
                choicesAfterOwnRoll, options.getFirst().size(), keptLowest, options.size(),
                other.getDiceRollsThisTurn().size());
    }

    public static void main(String[] args) {
        try {
            var trace = new StickerGrantTrace();
            trace.initializeModel();
            if (args[0].equals("activation-traits")) {
                trace.activationTraits();
                return;
            }
            if (args[0].equals("cast-traits")) {
                trace.castTraits();
                return;
            }
            if (args[0].equals("protection-traits")) {
                trace.protectionTraits();
                return;
            }
            if (args[0].equals("combat-traits")) {
                trace.combatTraits();
                return;
            }
            if (args[0].equals("traits")) {
                trace.additionalTraits();
                return;
            }
            for (String line : Files.readAllLines(Path.of(args[0]))) {
                String[] row = line.split("\t");
                trace.attack(row[0], row[1]);
            }
            for (String line : Files.readAllLines(Path.of(args[1]))) {
                String[] row = line.split("\t");
                trace.departure(row[0], row[1], ZoneType.valueOf(row[2]), row[3], row[4]);
            }
            for (String line : Files.readAllLines(Path.of(args[2]))) {
                String[] row = line.split("\t");
                trace.activation(row[0], row[1], row[2].equals("Friend"));
            }
            for (String line : Files.readAllLines(Path.of(args[3]))) {
                String[] row = line.split("\t");
                trace.combatHit(row[0], row[1]);
            }
            for (String line : Files.readAllLines(Path.of(args[4]))) {
                trace.printedCombatHit(line.split("\t")[0]);
            }
            trace.mana("Happy Dead Squirrel", "C", "Mind Stone");
            trace.mana("Happy Dead Squirrel", "C", "Leaden Myr");
            trace.mana("Unglued Pea-Brained Dinosaur", "C", "Leaden Myr");
            trace.mana("Unglued Pea-Brained Dinosaur", "C", "Mind Stone");
            trace.mana("Unique Charmed Pants", "G", "Llanowar Elves");
            trace.prowess();
            trace.printedTicketAbilities();
            trace.wolfSticker(false);
            trace.wolfSticker(true);
            trace.fightSticker(false);
            trace.fightSticker(true);
            for (String branch : List.of("bounced", "tickets", "sticker")) trace.pinata(branch);
            var types = List.of("Park Bleater", "Tusk and Whiskers", "Robo-Piñata");
            trace.doneForDay("empty", ApiType.Pump, null, List.of());
            trace.doneForDay("one-type", ApiType.Token, null, List.of("Park Bleater"));
            trace.doneForDay("none-on-resolution", ApiType.Token, "Park Bleater", List.of("Park Bleater"));
            trace.doneForDay("two-on-resolution", ApiType.PutCounter, "Robo-Piñata", types);
            trace.doneForDay("all-types", ApiType.Pump, null, types);
            trace.doneForDay("default-ticket", null, null, List.of("Park Bleater"));
            trace.lastVoyage("attached", "Grizzly Bears");
            trace.lastVoyage("source-left", "Grizzly Bears");
            trace.lastVoyage("empty-graveyard", null);
            trace.lastVoyage("protection", "White Knight");
            trace.lastVoyage("declined-sticker", "Grizzly Bears");
            trace.lineprancers("normal", false, true);
            trace.lineprancers("alone", true, false);
            trace.lineprancers("assisted", true, true);
        } catch (Throwable error) {
            error.printStackTrace();
            System.exit(1);
        }
        System.exit(0);
    }
}
