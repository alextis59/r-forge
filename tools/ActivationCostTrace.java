package forge.ai.simulation;

import forge.ai.ComputerUtil;
import forge.ai.ComputerUtilCost;
import forge.ai.FlatMonteCarloComboAssemblyTest;
import forge.ai.AiCostDecision;
import forge.card.mana.ManaAtom;
import forge.game.Game;
import forge.game.ability.ApiType;
import forge.game.card.Card;
import forge.game.combat.Combat;
import forge.game.cost.CostPayment;
import forge.game.cost.CostSacrifice;
import forge.game.cost.PaymentDecision;
import forge.game.phase.PhaseType;
import forge.game.player.Player;
import forge.game.spellability.SpellAbility;
import forge.game.zone.ZoneType;

public final class ActivationCostTrace extends SimulationTest {
    private Game mainPhase() {
        Game game = initAndCreateGame();
        game.getPhaseHandler().devModeSet(PhaseType.MAIN1, game.getPlayers().getFirst());
        return game;
    }

    private static void finish(Game game) {
        game.getAction().checkStateEffects(true);
        while (game.getStack().addAllTriggeredAbilitiesToStack()) {
            // Announcement can add more triggered abilities.
        }
    }

    private static void play(Game game, Player player, SpellAbility ability) {
        ability.setActivatingPlayer(player);
        if (!ComputerUtil.playStack(ability, player, game)) throw new AssertionError("Cannot play " + ability);
        finish(game);
    }

    private static void resolve(Game game) {
        if (game.getStack().isEmpty()) throw new AssertionError("Expected an object on the stack");
        game.getStack().resolveStack();
        finish(game);
    }

    private static SpellAbility activated(Card card, ApiType api) {
        return card.getSpellAbilities().stream().filter(a -> a.getApi() == api).findFirst().orElseThrow();
    }

    private void powerArtifact(Game game, Player actor, Card target) {
        Card card = addCardToZone("Power Artifact", actor, ZoneType.Hand);
        SpellAbility spell = card.getFirstSpellAbility();
        spell.getTargets().add(target);
        play(game, actor, spell);
        resolve(game);
    }

    private void runGrimMonolith() {
        Game game = mainPhase();
        Player actor = game.getPlayers().getFirst();
        Card rock = addCard("Grim Monolith", actor);
        addCards("Island", 2, actor);
        powerArtifact(game, actor, rock);
        SpellAbility mana = rock.getManaAbilities().getFirst();
        SpellAbility untap = activated(rock, ApiType.Untap);
        for (int i = 1; i <= 2; i++) {
            play(game, actor, mana);
            play(game, actor, untap);
            resolve(game);
            System.out.printf("TRACE activation-cost|grim-loop-%d|%d%n", i, actor.getManaPool().totalMana());
        }
        Card aura = actor.getCardsIn(ZoneType.Battlefield).stream()
                .filter(c -> c.getName().equals("Power Artifact")).findFirst().orElseThrow();
        game.getAction().moveToGraveyard(aura, null);
        finish(game);
        play(game, actor, mana);
        play(game, actor, untap);
        resolve(game);
        System.out.printf("TRACE activation-cost|grim-aura-gone|%d%n", actor.getManaPool().totalMana());
    }

    private void runFilter(boolean stolen) {
        Game game = mainPhase();
        Player actor = game.getPlayers().getFirst();
        Player opponent = game.getPlayers().getLast();
        Card prism = addCard("Celestial Prism", actor);
        addCards("Island", 2, actor);
        addCard(stolen ? "Mountain" : "Plains", stolen ? opponent : actor);
        powerArtifact(game, actor, prism);
        if (stolen) {
            prism.addTempController(opponent, game.getNextTimestamp());
            game.getAction().controllerChangeZoneCorrection(prism);
            finish(game);
        }
        SpellAbility filter = prism.getManaAbilities().getFirst();
        filter.getManaPart().setExpressChoice("U");
        play(game, stolen ? opponent : actor, filter);
        if (stolen) {
            System.out.printf("TRACE activation-cost|stolen-filter|%d|%d%n", actor.getManaPool().totalMana(), opponent.getManaPool().totalMana());
        } else {
            long tapped = actor.getCardsIn(ZoneType.Battlefield).stream().filter(Card::isTapped).count();
            System.out.printf("TRACE activation-cost|mana-filter|%d|%d%n", actor.getManaPool().totalMana(), tapped);
        }
    }

    private void runTraining(boolean colored) {
        Game game = mainPhase();
        Player actor = game.getPlayers().getFirst();
        addCards("Training Grounds", 2, actor);
        addCard("Forest", actor);
        Card creature = addCard(colored ? "Jade Mage" : "Sliver Queen", actor);
        play(game, actor, activated(creature, ApiType.Token));
        resolve(game);
        long result = actor.getCardsIn(ZoneType.Battlefield).stream()
                .filter(colored ? Card::isToken : Card::isTapped).count();
        System.out.printf("TRACE activation-cost|%s|%d%n", colored ? "colored-creature" : "minimum-one", result);
    }

    private void runGlobalAndDynamic() {
        Game global = mainPhase();
        Player actor = global.getPlayers().getFirst();
        Player opponent = global.getPlayers().getLast();
        addCard("Heartstone", actor);
        addCard("Forest", opponent);
        Card queen = addCard("Sliver Queen", opponent);
        play(global, opponent, activated(queen, ApiType.Token));
        resolve(global);
        System.out.printf("TRACE activation-cost|global-discount|%d%n", opponent.getCardsIn(ZoneType.Battlefield).stream().filter(Card::isToken).count());

        Game dynamic = mainPhase();
        Player defender = dynamic.getPlayers().getFirst();
        addCard("Forest", defender);
        addCard("Plains", defender);
        Card agatha = addCard("Agatha of the Vile Cauldron", defender);
        Card cavalry = addCard("Drogskol Cavalry", defender);
        SpellAbility growth = addCardToZone("Giant Growth", defender, ZoneType.Hand).getFirstSpellAbility();
        growth.getTargets().add(agatha);
        play(dynamic, defender, growth);
        resolve(dynamic);
        play(dynamic, defender, activated(cavalry, ApiType.Token));
        resolve(dynamic);
        System.out.printf("TRACE activation-cost|source-power|%d%n", defender.getCardsIn(ZoneType.Battlefield).stream().filter(Card::isToken).count());
    }

    private void runInvestigation() {
        Game game = mainPhase();
        Player actor = game.getPlayers().getFirst();
        addCard("Forest", actor);
        addCard("Forensic Gadgeteer", actor);
        addCardToZone("Island", actor, ZoneType.Library);
        play(game, actor, addCardToZone("Ornithopter", actor, ZoneType.Hand).getFirstSpellAbility());
        resolve(game);
        Card clue = actor.getCardsIn(ZoneType.Battlefield).stream().filter(Card::isToken).findFirst().orElseThrow();
        resolve(game);
        play(game, actor, activated(clue, ApiType.Draw));
        resolve(game);
        System.out.printf("TRACE activation-cost|discounted-clue|%d|%d%n", actor.getCardsIn(ZoneType.Hand).size(), game.getStack().size());

        for (int x : new int[] {1, 2}) {
            Game bishopGame = mainPhase();
            Player caster = bishopGame.getPlayers().getFirst();
            addCards("Forest", 4, caster);
            addCard("Bygone Bishop", caster);
            SpellAbility ballista = addCardToZone("Walking Ballista", caster, ZoneType.Hand).getFirstSpellAbility();
            ballista.setXManaCostPaid(x);
            play(bishopGame, caster, ballista);
            while (!bishopGame.getStack().isEmpty()) resolve(bishopGame);
            System.out.printf("TRACE activation-cost|investigate-stack-x-%d|%b%n", x,
                    caster.getCardsIn(ZoneType.Battlefield).stream().anyMatch(Card::isToken));
        }
    }

    private void runMixedFloors(boolean free) {
        Game game = mainPhase();
        Player actor = game.getPlayers().getFirst();
        String gadgeteer = "Forensic Gadgeteer";
        String ooze = "Mutagen Man, Living Ooze";
        addCard(free ? gadgeteer : ooze, actor);
        addCard(free ? ooze : gadgeteer, actor);
        play(game, actor, addCardToZone("Ornithopter", actor, ZoneType.Hand).getFirstSpellAbility());
        resolve(game);
        resolve(game);
        Card clue = actor.getCardsIn(ZoneType.Battlefield).stream().filter(Card::isToken).findFirst().orElseThrow();
        SpellAbility draw = activated(clue, ApiType.Draw);
        draw.setActivatingPlayer(actor);
        boolean paid = ComputerUtilCost.canPayCost(draw, actor, false);
        System.out.printf("TRACE activation-cost|mixed-floors-%b|%b%n", free, paid);
    }

    private void runBenchmark() {
        for (int batch = 0; batch < 9; batch++) {
            Game game = mainPhase();
            Player actor = game.getPlayers().getFirst();
            Card monolith = addCard("Grim Monolith", actor);
            addCards("Island", 2, actor);
            powerArtifact(game, actor, monolith);
            SpellAbility mana = monolith.getManaAbilities().getFirst();
            SpellAbility untap = activated(monolith, ApiType.Untap);
            long started = System.nanoTime();
            for (int i = 0; i < 100; i++) {
                play(game, actor, mana);
                play(game, actor, untap);
                resolve(game);
            }
            long elapsed = System.nanoTime() - started;
            if (actor.getManaPool().getAmountOfColor((byte) ManaAtom.COLORLESS) != 100
                    || actor.getManaPool().totalMana() != 100 || monolith.isTapped() || !game.getStack().isEmpty()) {
                throw new AssertionError("Expected exactly 100 colorless mana, an untapped Monolith, and an empty stack");
            }
            if (batch >= 2) System.out.printf("BENCH %d%n", elapsed);
        }
    }

    private void runThresholdLands() {
        String[][] cases = {{"Barbarian Ring", "Mountain"}, {"Cabal Pit", "Swamp"},
                {"Centaur Garden", "Forest"}, {"Nomad Stadium", "Plains"}};
        for (String[] row : cases) {
            Game game = mainPhase();
            Player actor = game.getPlayers().getFirst(), opponent = game.getPlayers().getLast();
            actor.setLife(20, null);
            opponent.setLife(20, null);
            Card source = addCard(row[0], actor);
            addCard(row[1], actor);
            Card bear = addCard("Grizzly Bears", actor), giant = addCard("Hill Giant", opponent);
            SpellAbility action = activated(source, switch (row[0]) {
                case "Barbarian Ring" -> ApiType.DealDamage;
                case "Nomad Stadium" -> ApiType.GainLife;
                default -> ApiType.Pump;
            });
            switch (row[0]) {
                case "Barbarian Ring" -> action.getTargets().add(opponent);
                case "Cabal Pit" -> action.getTargets().add(giant);
                case "Centaur Garden" -> action.getTargets().add(bear);
            }
            for (int i = 0; i < 6; i++) addCardToZone("Island", actor, ZoneType.Graveyard);
            action.setActivatingPlayer(actor);
            boolean atSix = action.canPlay();
            addCardToZone("Island", actor, ZoneType.Graveyard);
            if (atSix || !action.canPlay()) throw new AssertionError("Threshold for " + row[0]);
            play(game, actor, action);
            int graveyard = actor.getCardsIn(ZoneType.Graveyard).size();
            resolve(game);
            System.out.printf("TRACE activation-cost|land-threshold|%s|%b|%d|%d|%d|%d|%d|%d|%d%n",
                    row[0], atSix, graveyard, actor.getLife(), opponent.getLife(),
                    bear.getNetPower(), bear.getNetToughness(), giant.getNetPower(), giant.getNetToughness());
        }
    }

    private void runDesertCosts() {
        String[][] cases = {{"Hashep Oasis", "Forest"}, {"Ipnu Rivulet", "Island"},
                {"Ramunap Ruins", "Mountain"}, {"Shefet Dunes", "Plains"}};
        for (String[] row : cases) {
            Game game = mainPhase();
            Player actor = game.getPlayers().getFirst(), opponent = game.getPlayers().getLast();
            actor.setLife(20, null);
            opponent.setLife(20, null);
            Card source = addCard(row[0], actor);
            addCards(row[1], 4, actor);
            Card bear = addCard("Grizzly Bears", actor), giant = addCard("Hill Giant", opponent);
            for (int i = 0; i < 4; i++) addCardToZone("Island", opponent, ZoneType.Library);
            SpellAbility action = activated(source, switch (row[0]) {
                case "Hashep Oasis" -> ApiType.Pump;
                case "Ipnu Rivulet" -> ApiType.Mill;
                case "Ramunap Ruins" -> ApiType.DealDamage;
                default -> ApiType.PumpAll;
            });
            switch (row[0]) {
                case "Hashep Oasis" -> action.getTargets().add(bear);
                case "Ipnu Rivulet" -> action.getTargets().add(opponent);
            }
            play(game, actor, action);
            String sacrificed = actor.getCardsIn(ZoneType.Graveyard).getFirst().getName();
            resolve(game);
            System.out.printf("TRACE activation-cost|desert-cost|%s|%s|%d|%d|%d|%d|%d|%d|%d%n",
                    row[0], sacrificed, actor.getLife(), opponent.getLife(), opponent.getCardsIn(ZoneType.Graveyard).size(),
                    bear.getNetPower(), bear.getNetToughness(), giant.getNetPower(), giant.getNetToughness());
        }
    }

    private void runDesertCombat() {
        Game game = mainPhase();
        Player attacker = game.getPlayers().getFirst(), defender = game.getPlayers().getLast();
        attacker.setTeam(0);
        defender.setTeam(1);
        Card bear = addCard("Grizzly Bears", attacker), giant = addCard("Hill Giant", attacker);
        Card source = addCard("Desert", defender);
        var phases = game.getPhaseHandler();
        var combat = new Combat(attacker);
        phases.setCombat(combat);
        combat.addAttacker(bear, defender);
        phases.devModeSet(PhaseType.COMBAT_DECLARE_BLOCKERS, attacker, false, 1);
        SpellAbility action = activated(source, ApiType.DealDamage);
        action.setActivatingPlayer(defender);
        action.getTargets().add(bear);
        boolean beforeEnd = action.canPlay();
        phases.devModeSet(PhaseType.COMBAT_END, attacker, false, 1);
        boolean wrongTarget = action.canTarget(giant);
        if (beforeEnd || wrongTarget || !action.canTarget(bear) || !action.canPlay()) throw new AssertionError("Desert timing or target");
        play(game, defender, action);
        resolve(game);
        System.out.printf("TRACE activation-cost|desert-combat|%b|%b|%d%n", beforeEnd, wrongTarget, bear.getDamage());
    }

    private void runLandLifeSacrifices() {
        String[][] cases = {{"Diamond Valley", "Grizzly Bears", "variable"}, {"Miren, the Moaning Well", "Grizzly Bears", "variable"},
                {"Miren, the Moaning Well", "Grizzly Bears", "variable", "countered"},
                {"High Market", "Grizzly Bears"}, {"Phyrexia's Core", "Ornithopter"}};
        for (String[] row : cases) {
            Game game = mainPhase();
            Player actor = game.getPlayers().getFirst(), opponent = game.getPlayers().getLast();
            actor.setLife(20, null);
            Card source = addCard(row[0], actor), victim = addCard(row[1], actor);
            addCard("Forest", actor);
            addCards("Plains", 3, actor);
            addCard("Island", opponent);
            if (row.length >= 3) {
                SpellAbility growth = addCardToZone("Giant Growth", actor, ZoneType.Hand).getFirstSpellAbility();
                growth.getTargets().add(victim);
                play(game, actor, growth);
                resolve(game);
            }
            SpellAbility action = activated(source, ApiType.GainLife);
            play(game, actor, action);
            String paid = actor.getCardsIn(ZoneType.Graveyard).getLast().getName();
            boolean countered = row.length == 4;
            if (countered) {
                SpellAbility counter = addCardToZone("Stifle", opponent, ZoneType.Hand).getFirstSpellAbility();
                counter.getTargets().add(game.getStack().peekAbility());
                play(game, opponent, counter);
            }
            while (!game.getStack().isEmpty()) resolve(game);
            System.out.printf("TRACE activation-cost|land-life-sacrifice|%s|%b|%s|%d%n", row[0], countered, paid, actor.getLife());
        }
    }

    private void runLandDamagePayments() {
        for (String name : new String[]{"Keldon Megaliths", "Keldon Necropolis", "Rath's Edge", "Mouth of Ronom"}) {
            Game game = mainPhase();
            Player actor = game.getPlayers().getFirst(), opponent = game.getPlayers().getLast();
            Card source = addCard(name, actor), giant = addCard("Hill Giant", opponent);
            source.setTapped(false);
            int basicCount = switch (name) {
                case "Rath's Edge" -> 4;
                case "Keldon Megaliths" -> 2;
                default -> 5;
            };
            addCards("Mountain", basicCount, actor);
            SpellAbility action = activated(source, ApiType.DealDamage);
            action.setActivatingPlayer(actor);
            action.getTargets().add(giant);
            if (name.equals("Keldon Megaliths")) {
                Card land = addCardToZone("Island", actor, ZoneType.Hand);
                if (action.canPlay()) throw new AssertionError("Hellbent allowed a card in hand");
                actor.playLand(land, null);
            }
            if (name.equals("Keldon Necropolis")) addCard("Grizzly Bears", actor);
            if (name.equals("Mouth of Ronom")) addCard("Snow-Covered Mountain", actor);
            if (name.equals("Rath's Edge")) {
                var decision = new AiCostDecision(actor, action, false) {
                    @Override public PaymentDecision visit(CostSacrifice cost) {
                        return PaymentDecision.card(source);
                    }
                };
                if (!action.canPlay() || !new CostPayment(action.getPayCosts(), action).payComputerCosts(decision)) {
                    throw new AssertionError("Can't pay Rath's Edge with itself");
                }
                game.getStack().add(action);
                finish(game);
            } else {
                play(game, actor, action);
            }
            var graveyard = actor.getCardsIn(ZoneType.Graveyard);
            String paid = graveyard.isEmpty() ? "none" : graveyard.getLast().getName();
            resolve(game);
            boolean survived = opponent.getCardsIn(ZoneType.Battlefield).contains(giant);
            System.out.printf("TRACE activation-cost|land-damage-payment|%s|%s|%b|%d%n", name, paid, survived, survived ? giant.getDamage() : 0);
        }
    }

    private void runSacrificeLifeMeasures() {
        for (String[] row : new String[][]{
                {"Faith Healer", "Glorious Anthem"}, {"Bushmeat Poacher", "Grizzly Bears"},
                {"Bushmeat Poacher", "Grizzly Bears", "vortex"}}) {
            Game game = mainPhase();
            Player actor = game.getPlayers().getFirst(), opponent = game.getPlayers().getLast();
            actor.setLife(20, null);
            Card source = addCard(row[0], actor), victim = addCard(row[1], actor);
            source.setSickness(false);
            addCard("Forest", actor);
            addCard("Plains", actor);
            addCardToZone("Island", actor, ZoneType.Library);
            boolean blocked = row.length == 3;
            finish(game);
            if (row[0].equals("Bushmeat Poacher")) {
                SpellAbility growth = addCardToZone("Giant Growth", actor, ZoneType.Hand).getFirstSpellAbility();
                growth.getTargets().add(victim);
                play(game, actor, growth);
                resolve(game);
            }
            play(game, actor, activated(source, ApiType.GainLife));
            if (blocked) {
                addCard("Sulfuric Vortex", opponent);
                finish(game);
            }
            String paid = actor.getCardsIn(ZoneType.Graveyard).getLast().getName();
            resolve(game);
            System.out.printf("TRACE activation-cost|sacrifice-life-measure|%s|%b|%s|%d|%d%n",
                    row[0], blocked, paid, actor.getLife(), actor.getCardsIn(ZoneType.Hand).size());
        }
    }

    private void runStarlitSanctum() {
        for (boolean[] mode : new boolean[][]{{false, false}, {true, false}, {true, true}}) {
            Game game = mainPhase();
            Player actor = game.getPlayers().getFirst(), opponent = game.getPlayers().getLast();
            Card source = addCard("Starlit Sanctum", actor);
            addCard("Tireless Missionaries", actor);
            addCard("Grizzly Bears", actor);
            addCard("Plains", actor);
            addCard("Swamp", actor);
            actor.setLife(20, null);
            opponent.setLife(20, null);
            boolean loss = mode[0], hexproof = mode[1];
            SpellAbility action = activated(source, loss ? ApiType.LoseLife : ApiType.GainLife);
            if (loss) action.getTargets().add(opponent);
            play(game, actor, action);
            if (hexproof) {
                addCards("Plains", 3, opponent);
                SpellAbility protection = addCardToZone("Teferi's Protection", opponent, ZoneType.Hand).getFirstSpellAbility();
                play(game, opponent, protection);
                resolve(game);
            }
            String paid = actor.getCardsIn(ZoneType.Graveyard).getLast().getName();
            resolve(game);
            System.out.printf("TRACE activation-cost|starlit-sanctum|%b|%b|%s|%d|%d%n",
                    loss, hexproof, paid, actor.getLife(), opponent.getLife());
        }
    }

    private void runSacrificeDamage() {
        for (boolean sacrificeSource : new boolean[]{false, true}) {
            Game game = mainPhase();
            Player actor = game.getPlayers().getFirst(), opponent = game.getPlayers().getLast();
            opponent.setLife(20, null);
            Card bosh = addCard("Bosh, Iron Golem", actor), dynamo = addCard("Thran Dynamo", actor);
            addCards("Mountain", 4, actor);
            Card paid = sacrificeSource ? bosh : dynamo;
            SpellAbility action = activated(bosh, ApiType.DealDamage);
            action.setActivatingPlayer(actor);
            action.getTargets().add(opponent);
            var decision = new AiCostDecision(actor, action, false) {
                @Override public PaymentDecision visit(CostSacrifice cost) {
                    return PaymentDecision.card(paid);
                }
            };
            if (!action.canPlay() || !new CostPayment(action.getPayCosts(), action).payComputerCosts(decision)) {
                throw new AssertionError("Cannot sacrifice " + paid);
            }
            game.getStack().add(action);
            finish(game);
            resolve(game);
            System.out.printf("TRACE activation-cost|sacrifice-damage-mana-value|%s|%d%n", paid.getName(), opponent.getLife());
        }

        Game game = mainPhase();
        Player actor = game.getPlayers().getFirst(), opponent = game.getPlayers().getLast();
        Card ouphe = addCard("Aerie Ouphes", actor), angel = addCard("Serra Angel", opponent);
        addCard("Forest", actor);
        SpellAbility growth = addCardToZone("Giant Growth", actor, ZoneType.Hand).getFirstSpellAbility();
        growth.getTargets().add(ouphe);
        play(game, actor, growth);
        resolve(game);
        SpellAbility action = activated(ouphe, ApiType.DealDamage);
        action.getTargets().add(angel);
        play(game, actor, action);
        resolve(game);
        Card returned = actor.getCardsIn(ZoneType.Battlefield).stream().filter(c -> c.getName().equals("Aerie Ouphes")).findFirst().orElseThrow();
        resolve(game);
        boolean destroyed = opponent.getCardsIn(ZoneType.Graveyard).stream().anyMatch(c -> c.getName().equals("Serra Angel"));
        System.out.printf("TRACE activation-cost|sacrifice-damage-persist|%d|%b%n", returned.getNetPower(), destroyed);
    }

    public static void main(String[] args) {
        try {
            ActivationCostTrace trace = new ActivationCostTrace();
            trace.initializeModel();
            if (args.length == 1 && args[0].equals("--bench")) {
                trace.runBenchmark();
                return;
            }
            trace.runGrimMonolith();
            trace.runFilter(false);
            trace.runFilter(true);
            trace.runTraining(true);
            trace.runTraining(false);
            trace.runGlobalAndDynamic();
            trace.runInvestigation();
            trace.runMixedFloors(false);
            trace.runMixedFloors(true);
            trace.runThresholdLands();
            trace.runDesertCosts();
            trace.runDesertCombat();
            trace.runLandLifeSacrifices();
            trace.runLandDamagePayments();
            trace.runSacrificeLifeMeasures();
            trace.runStarlitSanctum();
            trace.runSacrificeDamage();
            new FlatMonteCarloComboAssemblyTest().theComboIsPutTogetherWhenAllItsCardsAreInHand("Grim Monolith + Power Artifact");
            System.out.println("Java passed the original Grim Monolith + Power Artifact combo assembly scenario.");
        } catch (Throwable problem) {
            problem.printStackTrace();
            System.exit(1);
        }
    }
}
