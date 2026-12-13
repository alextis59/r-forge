package forge.ai.simulation;

import forge.ai.AITest;
import forge.game.Game;
import forge.game.card.Card;
import forge.game.card.CounterType;
import forge.game.player.Player;
import forge.game.zone.ZoneType;
import java.nio.file.Files;
import java.nio.file.Path;

/** Run the original hold-up scoring methods on the same hands, permanents and open mana as Rust. */
public final class HoldTrace extends AITest {
    public void selectionPolicy(Path fixtures) throws Exception {
        forge.ai.AiProfileUtil.loadAllProfiles("res/ai");
        for (String line : Files.readAllLines(fixtures)) {
            if (line.isBlank() || line.startsWith("#")) continue;
            String[] f = line.split("\t");
            Game game = initAndCreateGame();
            Player ai = game.getPlayers().get(1);
            for (int zone = 1; zone <= 2; zone++) {
                if (f[zone].equals("-")) continue;
                for (String n : f[zone].split("\\|")) addCardToZone(n,ai,zone==1 ? ZoneType.Battlefield : ZoneType.Hand);
            }
            Card c = addCardToZone(f[3],ai,ZoneType.Library);
            var lobby = (forge.ai.LobbyPlayerAi) ai.getLobbyPlayer();
            lobby.setAiProfile("");
            boolean fallback = forge.ai.ComputerUtil.scryWillMoveCardToBottomOfLibrary(ai,c);
            lobby.setAiProfile("Default");
            boolean named = forge.ai.ComputerUtil.scryWillMoveCardToBottomOfLibrary(ai,c);
            System.out.println("TRACE scry-policy-" + f[0] + "|" + fallback + "|" + named);
        }
    }

    public void openings(Path fixtures) throws Exception {
        for (String row : Files.readAllLines(fixtures)) {
            if (row.isBlank() || row.startsWith("#")) continue;
            String[] f = row.split("\t");
            Game game = initAndCreateGame();
            Player p = game.getPlayers().get(1);
            for (String group : f[1].split("\\|")) {
                String[] entry = group.split(" ",2);
                for (int n=0; n<Integer.parseInt(entry[0]); n++) addCardToZone(entry[1],p,ZoneType.Library);
            }
            DeckPlan plan = DeckPlan.forSetting("auto",p);
            var hand = new forge.game.card.CardCollection();
            for (String name : f[2].split("\\|")) hand.add(addCardToZone(name,p,ZoneType.Hand));
            String diagnostic = OpeningHand.explain(p,hand,true,plan);
            double score = Double.parseDouble(diagnostic.split("score=")[1].split(",")[0]);
            var bottom = OpeningHand.toBottom(p,hand,1,true,plan);
            System.out.printf(java.util.Locale.ROOT, "TRACE opening-%s|%.6f|%s|%s%n",f[0],score,OpeningHand.keep(p,hand,0,true,plan,4),bottom.getFirst().getName());
        }
    }
    public void deckPlans(Path fixtures) throws Exception {
        for (String line : Files.readAllLines(fixtures)) {
            if (line.isBlank() || line.startsWith("#")) continue;
            String[] f = line.split("\t");
            Game game = initAndCreateGame();
            Player ai = game.getPlayers().get(1);
            for (String group : f[2].split("\\|")) {
                String[] card = group.split(" ",2);
                for (int i=0;i<Integer.parseInt(card[0]);i++) addCardToZone(card[1],ai,ZoneType.Library);
            }
            DeckPlan plan = DeckPlan.forSetting(f[1],ai);
            System.out.println("TRACE plan-" + f[0] + "|" + plan.describe() + "|" + plan.riskPercent + "|" + plan.manaDevelopmentExtra + "|" + plan.longPlayouts);
        }
    }

    public void strategyDecks(Path fixtures) throws Exception {
        for (String line : Files.readAllLines(fixtures)) {
            if (line.isBlank() || line.startsWith("#")) continue;
            String[] f = line.split("\t");
            Game g = initAndCreateGame();
            Player ai = g.getPlayers().get(1), opp = g.getPlayers().get(0);
            ai.setTeam(1);
            opp.setTeam(0);
            for (String group : f[1].split("\\|")) {
                String[] c = group.split(" ", 2);
                for (int i = 0; i < Integer.parseInt(c[0]); i++) addCardToZone(c[1], ai, ZoneType.Library);
            }
            for (int i = 0; i < 40; i++) addCardToZone("Island", opp, ZoneType.Library);
            ComboPlan plan = DeckPlan.forSetting("auto", ai).combos;
            String ranked = String.join(",", plan.getCombos().stream().map(c -> c.kind.name()
                .toLowerCase(java.util.Locale.ROOT).replace("_", "") + "/" + c.strength).toList());
            System.out.println("TRACE strategy-" + f[0] + "-scan|" + plan.getCardsScanned() + "|" + ranked);
            for (int step = 0; step < 4; step++) {
                if (step == 1 || step == 2) {
                    for (String name : f[step+1].split("\\|"))
                        addCardToZone(name, ai, step == 1 ? ZoneType.Hand : ZoneType.Battlefield);
                }
                if (step == 3)
                    while (opp.getCardsIn(ZoneType.Library).size() > 8)
                        opp.getZone(ZoneType.Library).remove(opp.getCardsIn(ZoneType.Library).getFirst());
                System.out.println("TRACE strategy-" + f[0] + "-" + step + "|" + plan.term(ai));
            }
        }
    }

    private static java.util.List<forge.item.PaperCard> sideboardCards(String text) {
        var cards = new java.util.ArrayList<forge.item.PaperCard>();
        if (!text.equals("-")) for (String group : text.split("\\|")) {
            String[] entry = group.split(" ", 2);
            var card = forge.model.FModel.getMagicDb().getCommonCards().getCard(entry[1]);
            if (card == null) throw new AssertionError(entry[1]);
            for (int i = 0; i < Integer.parseInt(entry[0]); i++) cards.add(card);
        }
        return cards;
    }

    public void sideboard(Path fixtures) throws Exception {
        for (String row : Files.readAllLines(fixtures)) {
            if (row.isBlank() || row.startsWith("#")) continue;
            String[] f = row.split("\t");
            Player ai = initAndCreateGame().getPlayers().get(1);
            var decks = new java.util.ArrayList<java.util.List<forge.item.PaperCard>>();
            var names = new java.util.ArrayList<String>();
            for (String opp : f[4].split(";")) {
                decks.add(sideboardCards(opp));
                names.add(f[0]);
            }
            var result = forge.ai.SideboardAdvisor.advise(ai, sideboardCards(f[2]), sideboardCards(f[3]), decks, names, Integer.parseInt(f[1]));
            System.out.println("TRACE board-" + f[0] + "-report|" + String.join("|", result.report));
            int i = 0;
            for (var swap : result.swaps)
                System.out.printf(java.util.Locale.ROOT, "TRACE board-%s-%d|%s|%s|%.6f%n", f[0], i++, swap.out.getName(), swap.in.getName(), swap.gain);
        }
    }

    public void damageLifeFloor(Path fixtures) throws Exception {
        for (String line : Files.readAllLines(fixtures)) {
            if (line.isBlank() || line.startsWith("#")) continue;
            String[] f = line.split("\t");
            Game g = initAndCreateGame();
            Player p = g.getPlayers().get(1), q = g.getPlayers().get(0);
            p.setTeam(1); q.setTeam(0);
            p.setLife(10, null); q.setLife(Integer.parseInt(f[2]), null);
            g.getPhaseHandler().devModeSet(forge.game.phase.PhaseType.MAIN1, p);
            for (String name : f[1].split("\\|")) addCard(name, q);
            for (int i = 0; i < 5; i++) addCardToZone("Plains", q, ZoneType.Library);
            for (String name : java.util.List.of("Swamp","Mountain","Plains")) addCards(name, 3, p);
            var sa = addCardToZone(f[3], p, ZoneType.Hand).getFirstSpellAbility();
            sa.setActivatingPlayer(p);
            if (sa.costHasManaX()) sa.setXManaCostPaid(Integer.parseInt(f[4]));
            g.getAction().checkStateEffects(true);
            if (!((forge.ai.PlayerControllerAi)p.getController()).playWithRollback(sa, a -> { a.resetTargets(); a.getTargets().add(q); }))
                throw new AssertionError("life floor cast " + f[0]);
            g.getStack().resolveStack(); g.getAction().checkStateEffects(true);
            System.out.printf("TRACE floor-%s|%d|%d|%d|%b%n", f[0], p.getLife(), q.getLife(), q.getCardsIn(ZoneType.Hand).size(), p.hasWon());
        }
    }

    public void ballista() {
        for (int x : new int[]{0, 1, 3}) {
            for (boolean doubleCounters : new boolean[]{false, true}) {
                Game g = initAndCreateGame();
                Player p = g.getPlayers().get(1), q = g.getPlayers().get(0);
                p.setTeam(1); q.setTeam(0); q.setLife(20, null);
                g.getPhaseHandler().devModeSet(forge.game.phase.PhaseType.MAIN1, p);
                addCards("Forest", 2 * x + 4, p);
                if (doubleCounters) addCard("Doubling Season", p);
                Card host = addCardToZone("Walking Ballista", p, ZoneType.Hand);
                var controller = (forge.ai.PlayerControllerAi)p.getController();
                var cast = host.getFirstSpellAbility();
                cast.setActivatingPlayer(p);
                cast.setXManaCostPaid(x);
                if (!controller.playWithRollback(cast, null)) throw new AssertionError("Ballista cast");
                g.getStack().resolveStack(); g.getAction().checkStateEffects(true);
                Card body = p.getCardsIn(ZoneType.Battlefield).stream().filter(c -> c.getName().equals("Walking Ballista")).findFirst().orElse(null);
                String label = "TRACE ballista-" + x + "-" + doubleCounters;
                System.out.printf("%s-enter|%d|%d%n", label, body == null ? 0 : body.getCounters(CounterType.getType("P1P1")), p.getCardsIn(ZoneType.Graveyard).size());
                if (body == null) continue;
                var grow = body.getSpellAbilities().stream().filter(a -> a.getApi() == forge.game.ability.ApiType.PutCounter).findFirst().orElseThrow();
                grow.setActivatingPlayer(p);
                if (!controller.playWithRollback(grow, null)) throw new AssertionError("Ballista growth");
                g.getStack().resolveStack();
                int counters = body.getCounters(CounterType.getType("P1P1"));
                System.out.printf("%s-grow|%d%n", label, counters);
                for (int i = 0; i < counters; i++) {
                    var shot = body.getSpellAbilities().stream().filter(a -> a.getApi() == forge.game.ability.ApiType.DealDamage).findFirst().orElseThrow();
                    shot.setActivatingPlayer(p);
                    if (!controller.playWithRollback(shot, a -> { a.resetTargets(); a.getTargets().add(q); })) throw new AssertionError("Ballista shot");
                    g.getAction().checkStateEffects(true);
                    System.out.printf("%s-shot-%d|%d|%d|%d%n", label, i, q.getLife(), g.getStack().size(), p.getCardsIn(ZoneType.Graveyard).size());
                    g.getStack().resolveStack();
                }
                System.out.printf("%s-done|%d%n", label, q.getLife());
            }
        }
    }

    public void comboAssembly(Path fixtures) throws Exception {
        for (String line : Files.readAllLines(fixtures)) {
            if (line.isBlank() || line.startsWith("#")) continue;
            String[] f = line.split("\t");
            Game g = initAndCreateGame();
            Player p = g.getPlayers().get(1);
            g.getPhaseHandler().devModeSet(forge.game.phase.PhaseType.MAIN1, p);
            addCards("Plains", Integer.parseInt(f[1]), p);
            for (int i = 0; i < 20; i++) addCardToZone("Plains", p, ZoneType.Library);
            var candidates = new java.util.ArrayList<forge.game.spellability.SpellAbility>();
            for (int i = 2; i < 5; i++) {
                if (f[i].equals("-")) continue;
                var zone = i == 2 ? ZoneType.Hand : i == 3 ? ZoneType.Battlefield : ZoneType.Graveyard;
                for (String name : f[i].split("\\|")) {
                    Card c = addCardToZone(name, p, zone);
                    if (zone == ZoneType.Hand && !c.isLand()) {
                        var sa = c.getFirstSpellAbility();
                        sa.setActivatingPlayer(p);
                        candidates.add(sa);
                    }
                }
            }
            var choice = forge.ai.simulation.ComboAssembly.next(p, candidates, a -> !a.getHostCard().getName().equals(f[5]));
            System.out.printf("TRACE assemble-%s|%s%n", f[0], choice == null ? "-" : choice.getHostCard().getName());
        }
    }

    public void finishingDraws(Path fixtures) throws Exception {
        for (String line : Files.readAllLines(fixtures)) {
            if (line.isBlank() || line.startsWith("#")) continue;
            String[] f = line.split("\t");
            Game g = initAndCreateGame();
            Player p = g.getPlayers().get(1), q = g.getPlayers().get(0);
            p.setTeam(1); q.setTeam(0);
            p.setLife(20, null); q.setLife(Integer.parseInt(f[4]), null);
            g.getPhaseHandler().devModeSet(forge.game.phase.PhaseType.MAIN1, p);
            for (int i = 0; i < 20; i++) addCardToZone("Plains", p, ZoneType.Library);
            for (int i = 0; i < Integer.parseInt(f[3]); i++) addCardToZone("Plains", q, ZoneType.Library);
            String[] mana = f[2].split(" ", 2);
            addCards(mana[1], Integer.parseInt(mana[0]), p);
            for (int i = 5; i <= 6; i++) {
                if (!f[i].equals("-")) for (String name : f[i].split("\\|")) addCard(name, i == 5 ? p : q);
            }
            var sa = addCardToZone(f[1], p, ZoneType.Hand).getFirstSpellAbility();
            sa.setActivatingPlayer(p);
            g.getAction().checkStateEffects(true);
            var pick = forge.ai.simulation.ComboAssembly.finish(p, java.util.List.of(sa), a -> true);
            int chosenX = pick != null && sa.costHasManaX() ? sa.getXManaCostPaid() : 0;
            System.out.printf("TRACE finish-%s-plan|%b|%d%n", f[0], pick != null, chosenX);
            sa.resetTargets();
            if (sa.costHasManaX()) sa.setXManaCostPaid(Integer.parseInt(f[7]));
            boolean paid = ((forge.ai.PlayerControllerAi)p.getController()).playWithRollback(sa, a -> {
                a.resetTargets(); a.getTargets().add(q);
            });
            if (!paid) throw new AssertionError("failed draw cast " + f[0]);
            g.getStack().resolveStack();
            g.getAction().checkStateEffects(true);
            if (!g.isGameOver()) g.getStack().addAllTriggeredAbilitiesToStack();
            System.out.printf("TRACE finish-%s-resolve|%d|%d|%d|%d%n", f[0], q.getLife(),
                q.getCardsIn(ZoneType.Hand).size(), q.getCardsIn(ZoneType.Library).size(), g.getStack().size());
            while (!g.isGameOver() && !g.getStack().isEmpty()) {
                g.getStack().resolveStack();
                g.getAction().checkStateEffects(true);
            }
            System.out.printf("TRACE finish-%s-done|%d|%b|%b|%d%n", f[0], q.getLife(), p.hasWon(), q.hasWon(),
                p.getCardsIn(ZoneType.Library).size());
        }
    }

    public void affinityCasts(Path fixtures) throws Exception {
        for (String row : Files.readAllLines(fixtures)) {
            if (row.isBlank() || row.startsWith("#")) continue;
            String[] f = row.split("\t");
            Game g = initAndCreateGame();
            Player p = g.getPlayers().get(1), opp = g.getPlayers().get(0);
            p.setTeam(1); opp.setTeam(0);
            g.getPhaseHandler().devModeSet(forge.game.phase.PhaseType.MAIN1, p);
            for (int i = 0; i < 5; i++) addCardToZone("Island", p, ZoneType.Library);
            for (int column = 2; column <= 4; column++) {
                if (f[column].equals("-")) continue;
                for (String group : f[column].split("\\|")) {
                    String[] entry = group.split(" ", 2);
                    for (int i = 0; i < Integer.parseInt(entry[0]); i++) {
                        Card c = addCard(entry[1], column == 4 ? opp : p);
                        c.setTapped(column == 3);
                    }
                }
            }
            var sa = addCardToZone(f[1], p, ZoneType.Hand).getFirstSpellAbility();
            sa.setActivatingPlayer(p);
            boolean paid = ((forge.ai.PlayerControllerAi)p.getController()).playWithRollback(sa, null);
            int stack = g.getStack().size();
            while (!g.getStack().isEmpty()) g.getStack().resolveStack();
            long untapped = p.getCardsIn(ZoneType.Battlefield).stream().filter(c -> c.isLand() && !c.isTapped()).count();
            System.out.printf("TRACE affinity-%s|%b|%d|%d|%d|%d%n", f[0], paid, stack, untapped,
                p.getCardsIn(ZoneType.Hand).size(), p.getCardsIn(ZoneType.Graveyard).size());
        }
    }

    public void run(Path fixtures, boolean strategic) throws Exception {
        for (String line : Files.readAllLines(fixtures)) {
            if (line.isBlank() || line.startsWith("#")) continue;
            String[] f = line.split("\t");
            Game game = initAndCreateGame();
            Player ai = game.getPlayers().get(1), opponent = game.getPlayers().get(0);
            for (int i = 1; i <= 4; i++) {
                if (f[i].equals("-")) continue;
                for (String name : f[i].split("\\|")) {
                    Player owner = i <= 2 ? ai : opponent;
                    Card card = addCardToZone(name, owner, i % 2 == 1 ? ZoneType.Battlefield : ZoneType.Hand);
                    card.setSickness(false);
                    if (name.equals("Aether Vial")) card.addCounterInternal(CounterType.getType("CHARGE"), 2, owner, false, null, null);
                }
            }
            var cfg = new FlatMonteCarloPicker.Config();
            if (strategic) {
                StringBuilder values = new StringBuilder();
                for (int weight : new int[] {0, 50, 100, 175}) {
                    cfg.strategicWeightPercent = weight;
                    int bonus = 0;
                    for (Card c : ai.getCardsIn(ZoneType.Hand)) {
                        if (c.getFirstSpellAbility() != null) bonus += StrategicEvaluator.selectionBonus(c.getFirstSpellAbility(), cfg);
                    }
                    values.append("|").append(StrategicEvaluator.adjust(ai, cfg)).append("/").append(bonus);
                }
                System.out.println("TRACE strategic-" + f[0] + values);
                continue;
            }
            cfg.categoryHold = true;
            int classified = FlatMonteCarloPicker.holdUpBonus(ai, cfg);
            cfg.categoryHold = false;
            int legacy = FlatMonteCarloPicker.holdUpBonus(ai, cfg);
            cfg.categoryHold = true;
            cfg.controlFactor = FlatMonteCarloPicker.controlFactor(ai);
            int factor = (int) Math.round(100 * cfg.controlFactor);
            System.out.println("TRACE hold-" + f[0] + "|" + classified + "|" + legacy + "|" + factor + "|" + FlatMonteCarloPicker.holdUpBonus(ai, cfg));
        }
    }
}
