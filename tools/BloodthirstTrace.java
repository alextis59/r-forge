package forge.ai.simulation;

import forge.ai.ComputerUtil;
import forge.ai.LobbyPlayerAi;
import forge.ai.PlayerControllerAi;
import forge.deck.Deck;
import forge.game.Game;
import forge.game.GameEntity;
import forge.game.GameEntityCounterTable;
import forge.game.GameRules;
import forge.game.GameStage;
import forge.game.GameType;
import forge.game.Match;
import forge.game.ability.ApiType;
import forge.game.card.Card;
import forge.game.card.CardDamageTable;
import forge.game.card.CounterEnumType;
import forge.game.combat.Combat;
import forge.game.combat.CombatUtil;
import forge.game.phase.PhaseType;
import forge.game.player.Player;
import forge.game.player.RegisteredPlayer;
import forge.game.spellability.SpellAbility;
import forge.game.zone.ZoneType;

import java.util.ArrayList;
import java.util.List;

/** Compare entry counters using real damage, prevention, cast triggers and turn changes. */
public final class BloodthirstTrace extends SimulationTest {
    private Game fixture() {
        Game game = initAndCreateGame();
        Player actor = game.getPlayers().getFirst(), opponent = game.getPlayers().getLast();
        actor.setTeam(0);
        opponent.setTeam(1);
        actor.setLife(20, null);
        opponent.setLife(20, null);
        for (Player player : game.getPlayers()) {
            for (int i = 0; i < 8; i++) addCardToZone("Forest", player, ZoneType.Library);
        }
        game.setStartingPlayer(actor);
        game.getPhaseHandler().devModeSet(PhaseType.MAIN1, actor, 1);
        return game;
    }

    private static void finish(Game game) {
        game.getAction().checkStateEffects(true);
        game.getStack().addAllTriggeredAbilitiesToStack();
    }

    private static void resolve(Game game) {
        while (!game.getStack().isEmpty()) {
            resolveTop(game);
        }
    }

    private static void resolveTop(Game game) {
        game.getStack().resolveStack();
        finish(game);
    }

    private static void queue(Player player, SpellAbility ability) {
        Game game = player.getGame();
        ability.setActivatingPlayer(player);
        game.getPhaseHandler().setPriority(player);
        if (!ComputerUtil.playStack(ability, player, game)) throw new AssertionError("Cannot play " + ability);
        finish(game);
    }

    private static void play(Player player, SpellAbility ability) {
        queue(player, ability);
        resolve(player.getGame());
    }

    private void cast(Player player, String name, Player target) {
        SpellAbility ability = addCardToZone(name, player, ZoneType.Hand).getFirstSpellAbility();
        if (target != null) ability.getTargets().add(target);
        play(player, ability);
    }

    private SpellAbility atCreature(Player player, String name, Card target) {
        SpellAbility ability = addCardToZone(name, player, ZoneType.Hand).getFirstSpellAbility();
        ability.getTargets().add(target);
        return ability;
    }

    private static void resolveChoosingRetaliation(Game game, Player actor, GameEntity target, boolean excludeSource) {
        actor.runWithController(() -> resolveTop(game), new PlayerControllerAi(game, actor, actor.getLobbyPlayer()) {
            @Override
            public void orderAndPlaySimultaneousSa(List<SpellAbility> abilities) {
                for (SpellAbility ability : abilities) {
                    if (ability.isTrigger() && ability.getApi() == ApiType.DealDamage) {
                        ability.resetTargets();
                        if (excludeSource && ability.canTarget(ability.getHostCard())) {
                            throw new AssertionError("Retaliation can target its own source");
                        }
                        if (!ability.canTarget(target)) throw new AssertionError("Illegal retaliation target: " + target);
                        ability.getTargets().add(target);
                        if (!ComputerUtil.playStack(ability, actor, game)) throw new AssertionError("Could not stack retaliation");
                    } else {
                        super.orderAndPlaySimultaneousSa(List.of(ability));
                    }
                }
            }
        });
    }

    private void retaliation() {
        for (String mode : List.of("opponent", "battle", "ward")) {
            Game game = fixture();
            Player actor = game.getPlayers().getFirst(), opponent = game.getPlayers().getLast();
            Card source = addCard("Boros Reckoner", actor);
            addCard("Mountain", opponent);
            Card battle = mode.equals("battle") ? addCard("Invasion of Zendikar", actor) : null;
            if (battle != null) {
                battle.setCounters(CounterEnumType.DEFENSE, 3);
                battle.setProtectingPlayer(opponent);
            }
            Card warded = mode.equals("ward") ? addCard("Waterfall Aerialist", opponent) : null;
            GameEntity target = battle != null ? battle : warded != null ? warded : opponent;
            queue(opponent, atCreature(opponent, mode.equals("battle") ? "Shock" : "Lightning Bolt", source));
            resolveChoosingRetaliation(game, actor, target, false);
            finish(game);
            int triggers = game.getStack().size();
            resolve(game);
            System.out.printf("TRACE bloodthirst|retaliation|%s|%d|%d|%d|%b|%b%n",
                    mode, triggers, opponent.getLife(), battle == null ? 0 : battle.getCounters(CounterEnumType.DEFENSE),
                    warded != null && warded.isInZone(ZoneType.Battlefield), source.isInZone(ZoneType.Battlefield));
        }
        for (String mode : List.of("no-target", "damage", "bounce")) {
            Game game = fixture();
            Player actor = game.getPlayers().getFirst(), opponent = game.getPlayers().getLast();
            Card source = addCard("Needletooth Raptor", actor);
            Card bear = mode.equals("no-target") ? null : addCard("Grizzly Bears", opponent);
            addCard("Mountain", opponent);
            addCard("Island", opponent);
            queue(opponent, atCreature(opponent, "Shock", source));
            resolveTop(game);
            int triggers = game.getStack().size();
            if (mode.equals("bounce")) queue(opponent, atCreature(opponent, "Unsummon", bear));
            resolve(game);
            System.out.printf("TRACE bloodthirst|needletooth|%s|%d|%b|%b%n", mode, triggers,
                    bear != null && bear.isInZone(ZoneType.Hand), bear != null && bear.isInZone(ZoneType.Graveyard));
        }
    }

    private void nemesis() {
        for (String mode : List.of("player", "prevented", "creature", "redirected", "frozen-life")) {
            Game game = fixture();
            Player actor = game.getPlayers().getFirst(), opponent = game.getPlayers().getLast();
            Card source = addCard("Screaming Nemesis", actor);
            Card bear = addCard("Grizzly Bears", opponent);
            Card giant = mode.equals("redirected") ? addCard("Palisade Giant", opponent) : null;
            Card emperion = mode.equals("frozen-life") ? addCard("Platinum Emperion", opponent) : null;
            addCard("Mountain", opponent);
            addCards("Plains", 2, opponent);
            if (mode.equals("prevented")) {
                for (int i = 0; i < 2; i++) {
                    Card healer = addCard("Samite Healer", actor);
                    healer.setSickness(false);
                    SpellAbility protect = activated(healer, ApiType.PreventDamage);
                    protect.getTargets().add(opponent);
                    play(actor, protect);
                }
            }
            queue(opponent, atCreature(opponent, "Shock", source));
            resolveChoosingRetaliation(game, actor, mode.equals("creature") ? bear : opponent, true);
            resolve(game);
            int afterHit = opponent.getLife();
            int redirectedDamage = giant == null ? 0 : giant.getDamage();
            if (emperion != null) game.getAction().moveToGraveyard(emperion, null);
            game.getAction().moveToGraveyard(source, null);
            finish(game);
            var phases = game.getPhaseHandler();
            phases.devModeSet(PhaseType.END_OF_TURN, actor, 1);
            if (!phases.devAdvanceThroughTurnEnd(PhaseType.UPKEEP, () -> resolve(game))) {
                throw new AssertionError("Could not begin the opponent's next turn");
            }
            phases.devModeSet(PhaseType.MAIN1, opponent, phases.getTurn());
            cast(opponent, "Revitalize", null);
            long effects = actor.getCardsIn(ZoneType.Command).stream().filter(c -> c.getName().startsWith("Screaming Nemesis")).count();
            System.out.printf("TRACE bloodthirst|nemesis|%s|%d|%d|%d|%d%n", mode, afterHit, opponent.getLife(), redirectedDamage, effects);
        }
    }

    private void indoraptor() {
        String name = "Indoraptor, the Perfect Hybrid";
        for (String mode : List.of("lethal", "pay", "decline", "grown", "prevented", "tokens-only")) {
            Game game = fixture();
            Player actor = game.getPlayers().getFirst(), opponent = game.getPlayers().getLast();
            Card source;
            if (mode.equals("grown")) {
                addCards("Mountain", 2, actor);
                addCard("Swamp", actor);
                addCards("Forest", 2, actor);
                cast(actor, "Shock", opponent);
                cast(actor, name, null);
                source = find(actor, name);
            } else {
                source = addCard(name, actor);
            }
            addCard("Mountain", opponent);
            Card other = switch (mode) {
                case "pay" -> addCard("Llanowar Elves", opponent);
                case "decline" -> addCard("Grizzly Bears", opponent);
                default -> null;
            };
            if (mode.equals("pay")) opponent.setLife(2, null);
            if (mode.equals("tokens-only")) {
                addCards("Plains", 2, opponent);
                addCard("Mountain", opponent);
                cast(opponent, "Raise the Alarm", null);
            }
            if (mode.equals("prevented")) {
                for (int i = 0; i < 2; i++) {
                    Card healer = addCard("Samite Healer", actor);
                    healer.setSickness(false);
                    SpellAbility protect = activated(healer, ApiType.PreventDamage);
                    protect.getTargets().add(source);
                    play(actor, protect);
                }
            }
            int counters = source.getCounters(CounterEnumType.P1P1);
            String burn = mode.equals("grown") || mode.equals("prevented") ? "Shock" : "Lightning Bolt";
            queue(opponent, atCreature(opponent, burn, source));
            resolveTop(game);
            int triggers = game.getStack().size();
            if (mode.equals("grown")) queue(actor, atCreature(actor, "Giant Growth", source));
            resolve(game);
            long tokens = opponent.getCardsIn(ZoneType.Battlefield).stream().filter(Card::isToken).count();
            System.out.printf("TRACE bloodthirst|indoraptor|%s|%d|%d|%d|%b|%b|%d%n", mode, counters, triggers,
                    opponent.getLife(), source.isInZone(ZoneType.Battlefield), other != null && other.isInZone(ZoneType.Battlefield), tokens);
        }

        Game game = fixture();
        Player actor = game.getPlayers().getFirst(), opponent = game.getPlayers().getLast();
        Card source = addCard(name, actor);
        Card elf = addCard("Llanowar Elves", opponent), lion = addCard("Silvercoat Lion", opponent);
        Combat combat = startCombat(actor, opponent, source);
        game.getPhaseHandler().devModeSet(PhaseType.COMBAT_DECLARE_BLOCKERS, actor, false, 1);
        combat.addBlocker(source, elf);
        combat.addBlocker(source, lion);
        combat.setBlocked(source, true);
        combat.orderBlockersForDamageAssignment();
        combat.orderAttackersForDamageAssignment();
        finish(game);
        game.getPhaseHandler().devModeSet(PhaseType.COMBAT_DAMAGE, actor, false, 1);
        if (!combat.assignCombatDamage(false)) throw new AssertionError("Combat assigned no damage");
        combat.dealAssignedDamage();
        finish(game);
        int triggers = game.getStack().size();
        resolve(game);
        System.out.printf("TRACE bloodthirst|indoraptor-combat|%d|%d|%b%n", triggers, opponent.getLife(), source.isInZone(ZoneType.Battlefield));
    }

    private void damageReceivedEffects() {
        Game game = fixture();
        Player actor = game.getPlayers().getFirst(), opponent = game.getPlayers().getLast();
        Card sailback = addCard("Snapping Sailback", actor);
        Card raptor = addCard("Ripjaw Raptor", actor);
        Card aegisaur = addCard("Bellowing Aegisaur", actor);
        for (int i = 0; i < 2; i++) {
            addCard("Mountain", opponent);
            play(opponent, atCreature(opponent, "Shock", sailback));
        }
        int self = sailback.getCounters(CounterEnumType.P1P1);
        addCard("Mountain", opponent);
        play(opponent, atCreature(opponent, "Shock", raptor));
        int hand = actor.getCardsIn(ZoneType.Hand).size();
        addCard("Mountain", opponent);
        play(opponent, atCreature(opponent, "Shock", aegisaur));
        System.out.printf("TRACE bloodthirst|enrage-effects|%d|%d|%d|%d|%d%n", self, hand,
                sailback.getCounters(CounterEnumType.P1P1), raptor.getCounters(CounterEnumType.P1P1), aegisaur.getCounters(CounterEnumType.P1P1));

        game = fixture();
        actor = game.getPlayers().getFirst();
        opponent = game.getPlayers().getLast();
        Card nest = addCard("Hornet Nest", actor);
        addCard("Mountain", opponent);
        play(opponent, atCreature(opponent, "Lightning Bolt", nest));
        long tokens = actor.getCardsIn(ZoneType.Battlefield).stream().filter(Card::isToken).count();
        System.out.printf("TRACE bloodthirst|enrage-tokens|%d|%b%n", tokens, nest.isInZone(ZoneType.Battlefield));
    }

    private static Card find(Player player, String name) {
        return player.getCardsIn(ZoneType.Battlefield).stream()
                .filter(c -> c.getName().equals(name)).findFirst().orElseThrow();
    }

    private static int counters(Player player, String name) {
        return find(player, name).getCounters(CounterEnumType.P1P1);
    }

    private void fixed() {
        for (String mode : List.of("none", "damage", "life-loss")) {
            Game game = fixture();
            Player actor = game.getPlayers().getFirst(), opponent = game.getPlayers().getLast();
            addCards("Mountain", 3, actor);
            addCards("Swamp", 2, actor);
            if (mode.equals("damage")) cast(actor, "Shock", opponent);
            if (mode.equals("life-loss")) cast(actor, "Sign in Blood", opponent);
            cast(actor, "Stormblood Berserker", null);
            System.out.printf("TRACE bloodthirst|fixed|%s|%d|%d%n", mode, counters(actor, "Stormblood Berserker"), opponent.getLife());
        }
    }

    private void variable() {
        String name = "Petrified Wood-Kin";
        for (String mode : List.of("two-hits", "prevented-one", "prevented-all", "infect", "self", "previous-turn", "scales", "solemnity")) {
            Game game = fixture();
            Player actor = game.getPlayers().getFirst(), opponent = game.getPlayers().getLast();
            addCards("Mountain", 2, actor);
            addCards("Swamp", 2, actor);
            addCards("Forest", 7, actor);
            if (mode.equals("scales")) addCard("Hardened Scales", actor);
            if (mode.equals("solemnity")) addCard("Solemnity", opponent);
            finish(game);
            if (mode.equals("infect")) {
                Card stinger = addCard("Plague Stinger", actor);
                CardDamageTable hits = new CardDamageTable();
                hits.put(stinger, opponent, 1);
                game.getAction().dealDamage(true, hits, new CardDamageTable(), new GameEntityCounterTable(), null);
                finish(game);
                resolve(game);
            } else if (mode.equals("self")) {
                cast(actor, "Lightning Bolt", actor);
            } else {
                if (mode.startsWith("prevented")) {
                    int count = mode.equals("prevented-all") ? 2 : 1;
                    for (int i = 0; i < count; i++) {
                        Card healer = addCard("Samite Healer", opponent);
                        healer.setSickness(false);
                        SpellAbility ability = healer.getSpellAbilities().stream().filter(a -> a.getApi() == ApiType.PreventDamage).findFirst().orElseThrow();
                        ability.getTargets().add(opponent);
                        play(opponent, ability);
                    }
                }
                cast(actor, mode.equals("prevented-all") ? "Shock" : "Lightning Bolt", opponent);
                if (mode.equals("two-hits")) {
                    cast(actor, "Shock", opponent);
                    cast(actor, "Sign in Blood", opponent);
                }
                if (mode.equals("previous-turn")) {
                    var phase = game.getPhaseHandler();
                    for (Player next : List.of(opponent, actor)) {
                        phase.devModeSet(PhaseType.END_OF_TURN, phase.getPlayerTurn(), phase.getTurn());
                        if (!phase.devAdvanceThroughTurnEnd(PhaseType.UPKEEP, () -> resolve(game))
                                || phase.getPlayerTurn() != next) throw new AssertionError("Could not begin the next turn");
                    }
                    phase.devModeSet(PhaseType.MAIN1, actor, phase.getTurn());
                }
            }
            cast(actor, name, null);
            System.out.printf("TRACE bloodthirst|variable|%s|%d|%d|%d|%d%n",
                    mode, counters(actor, name), actor.getLife(), opponent.getLife(), opponent.getPoisonCounters());
        }
    }

    private void bloodlord() {
        Game game = fixture();
        Player actor = game.getPlayers().getFirst(), opponent = game.getPlayers().getLast();
        Card lord = addCard("Bloodlord of Vaasgoth", actor);
        addCard("Mountain", actor);
        addCards("Swamp", 8, actor);
        cast(actor, "Shock", opponent);
        String name = "Vampire Outcasts";
        cast(actor, name, null);
        int first = counters(actor, name);
        game.getAction().moveToGraveyard(lord, null);
        Card returned = game.getAction().moveToHand(find(actor, name), null);
        finish(game);
        play(actor, returned.getFirstSpellAbility());
        System.out.printf("TRACE bloodthirst|bloodlord|%d|%d%n", first, counters(actor, name));
    }

    private void instantProtection() {
        Game game = fixture();
        Player actor = game.getPlayers().getFirst(), opponent = game.getPlayers().getLast();
        addCards("Forest", 7, actor);
        cast(actor, "Petrified Wood-Kin", null);
        SpellAbility bolt = addCardToZone("Lightning Bolt", opponent, ZoneType.Hand).getFirstSpellAbility();
        bolt.setActivatingPlayer(opponent);
        System.out.printf("TRACE bloodthirst|instant-protection|%b%n", bolt.canTarget(find(actor, "Petrified Wood-Kin")));
    }

    private void gristleback() {
        Game game = fixture();
        Player actor = game.getPlayers().getFirst(), opponent = game.getPlayers().getLast();
        addCard("Mountain", actor);
        addCards("Forest", 3, actor);
        cast(actor, "Shock", opponent);
        String name = "Gristleback";
        cast(actor, name, null);
        int count = counters(actor, name);
        SpellAbility gain = find(actor, name).getSpellAbilities().stream().filter(a -> a.getApi() == ApiType.GainLife).findFirst().orElseThrow();
        play(actor, gain);
        System.out.printf("TRACE bloodthirst|gristleback|%d|%d%n", count, actor.getLife());
    }

    private void teams() {
        var players = new ArrayList<RegisteredPlayer>();
        for (int i = 0; i < 4; i++) {
            var registered = new RegisteredPlayer(new Deck()).setPlayer(new LobbyPlayerAi("Player " + i, null));
            registered.setTeamNumber(i / 2);
            players.add(registered);
        }
        var rules = new GameRules(GameType.Constructed);
        rules.addAppliedVariant(GameType.TwoHeadedGiant);
        Game game = new Game(players, rules, new Match(rules, players, "Bloodthirst team fixture"));
        game.setAge(GameStage.Play);
        Player actor = game.getPlayers().get(0), ally = game.getPlayers().get(1);
        Player opponent = game.getPlayers().get(2), other = game.getPlayers().get(3);
        game.setStartingPlayer(actor);
        game.getPhaseHandler().devModeSet(PhaseType.MAIN1, actor, 1);
        addCards("Forest", 7, actor);
        addCards("Mountain", 2, other);
        cast(other, "Lightning Bolt", ally);
        cast(other, "Shock", opponent);
        String name = "Petrified Wood-Kin";
        cast(actor, name, null);
        System.out.printf("TRACE bloodthirst|teams|%d%n", counters(actor, name));
    }

    private static SpellAbility activated(Card card, ApiType api) {
        return card.getSpellAbilities().stream().filter(a -> a.isAbility() && a.getApi() == api).findFirst().orElseThrow();
    }

    private static Combat startCombat(Player actor, Player opponent, Card attacker) {
        var phases = actor.getGame().getPhaseHandler();
        phases.devModeSet(PhaseType.COMBAT_DECLARE_ATTACKERS, actor, 1);
        Combat combat = new Combat(actor);
        phases.setCombat(combat);
        combat.addAttacker(attacker, opponent);
        return combat;
    }

    private void firebird() {
        String name = "Skarrgan Firebird";
        for (String mode : List.of("no-damage", "life-loss", "damage", "exiled")) {
            Game game = fixture();
            Player actor = game.getPlayers().getFirst(), opponent = game.getPlayers().getLast();
            addCard("Mountain", actor);
            addCards("Swamp", 2, actor);
            addCards("Mountain", 3, opponent);
            Card bird = addCardToZone(name, opponent, ZoneType.Graveyard);
            if (mode.equals("damage") || mode.equals("exiled")) cast(actor, "Lightning Bolt", actor);
            if (mode.equals("life-loss")) cast(actor, "Sign in Blood", actor);
            SpellAbility action = activated(bird, ApiType.ChangeZone);
            action.setActivatingPlayer(opponent);
            boolean available = action.canPlay();
            if (available) queue(opponent, action);
            if (mode.equals("exiled")) game.getAction().exile(bird, null, null);
            resolve(game);
            boolean hand = opponent.getCardsIn(ZoneType.Hand).stream().anyMatch(card -> card.getName().equals(name));
            boolean exile = opponent.getCardsIn(ZoneType.Exile).stream().anyMatch(card -> card.getName().equals(name));
            System.out.printf("TRACE bloodthirst|firebird|%s|%b|%b|%b%n", mode, available, hand, exile);
        }
    }

    private void powerBlockers() {
        String[][] cases = {{"Skarrgan Pit-Skulk", "Ornithopter", "Llanowar Elves", "Grizzly Bears"},
                {"Battering Wurm", "Hill Giant", "Rumbling Baloth", "Craw Wurm"}};
        for (String[] row : cases) {
            Game game = fixture();
            Player actor = game.getPlayers().getFirst(), opponent = game.getPlayers().getLast();
            Card attacker = addCard(row[0], actor);
            addCard("Forest", actor);
            Card small = addCard(row[1], opponent), equal = addCard(row[2], opponent), large = addCard(row[3], opponent);
            startCombat(actor, opponent, attacker);
            finish(game);
            System.out.printf("TRACE bloodthirst|power-blockers|%s|%b|%b|%b%n",
                    row[0], CombatUtil.canBlock(attacker, small), CombatUtil.canBlock(attacker, equal), CombatUtil.canBlock(attacker, large));
            if (row[0].equals("Skarrgan Pit-Skulk")) {
                SpellAbility growth = addCardToZone("Giant Growth", actor, ZoneType.Hand).getFirstSpellAbility();
                growth.getTargets().add(attacker);
                play(actor, growth);
                System.out.printf("TRACE bloodthirst|power-blockers-pumped|%b|%b|%b%n",
                        CombatUtil.canBlock(attacker, small), CombatUtil.canBlock(attacker, equal), CombatUtil.canBlock(attacker, large));
            }
        }
    }

    private void bloodscale() {
        Game game = fixture();
        Player actor = game.getPlayers().getFirst(), opponent = game.getPlayers().getLast();
        Card source = addCard("Burning-Tree Bloodscale", actor), blocker = addCard("Grizzly Bears", opponent);
        addCard("Mountain", actor);
        addCard("Forest", actor);
        addCards("Plains", 4, actor);
        Combat combat = startCombat(actor, opponent, source);
        SpellAbility require = activated(source, ApiType.MustBlock);
        require.getTargets().add(blocker);
        play(actor, require);
        boolean required = CombatUtil.validateBlocks(combat, opponent) != null;
        boolean legalWhenRequired = CombatUtil.canBlock(source, blocker, combat);
        SpellAbility prohibit = activated(source, ApiType.Effect);
        prohibit.getTargets().add(blocker);
        play(actor, prohibit);
        boolean legalAfterward = CombatUtil.canBlock(source, blocker, combat);
        boolean mayDecline = CombatUtil.validateBlocks(combat, opponent) == null;
        System.out.printf("TRACE bloodthirst|bloodscale|%b|%b|%b|%b%n",
                required, legalWhenRequired, legalAfterward, mayDecline);
    }

    private void rabbleRouser() {
        for (String mode : List.of("present", "departed", "negative")) {
            Game game = fixture();
            Player actor = game.getPlayers().getFirst(), opponent = game.getPlayers().getLast();
            Card source = addCard("Rabble-Rouser", actor), attacker = addCard("Grizzly Bears", actor);
            Card nonattacker = addCard("Silvercoat Lion", actor);
            source.setSickness(false);
            addCard("Mountain", actor);
            addCard("Forest", actor);
            startCombat(actor, opponent, attacker);
            SpellAbility pump = activated(source, ApiType.PumpAll);
            String spell = mode.equals("negative") ? "Shrink" : "Giant Growth";
            SpellAbility growth = addCardToZone(spell, actor, ZoneType.Hand).getFirstSpellAbility();
            growth.getTargets().add(source);
            if (mode.equals("departed")) play(actor, growth);
            queue(actor, pump);
            if (mode.equals("departed")) {
                game.getAction().moveToHand(source, null);
                finish(game);
                resolve(game);
            } else {
                play(actor, growth);
            }
            System.out.printf("TRACE bloodthirst|rabble-rouser|%s|%d|%d%n", mode, attacker.getNetPower(), nonattacker.getNetPower());
        }
    }

    public static void main(String[] args) {
        var trace = new BloodthirstTrace();
        trace.initializeModel();
        trace.fixed();
        trace.variable();
        trace.instantProtection();
        trace.bloodlord();
        trace.gristleback();
        trace.teams();
        trace.firebird();
        trace.powerBlockers();
        trace.bloodscale();
        trace.rabbleRouser();
        trace.indoraptor();
        trace.damageReceivedEffects();
        trace.retaliation();
        trace.nemesis();
    }
}
