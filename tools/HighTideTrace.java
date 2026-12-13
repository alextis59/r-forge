package forge.ai;

import forge.game.Game;
import forge.game.card.Card;
import forge.game.phase.PhaseType;
import forge.game.player.Player;
import forge.game.zone.ZoneType;
import java.util.List;

final class HighTideTrace {
    private static String pool(Player p) {
        int snow = 0;
        for (var unit : p.getManaPool()) if (unit.isSnow()) snow++;
        return p.getManaPool().getAmountOfColor((byte)1) + "/" +
                p.getManaPool().getAmountOfColor((byte)2) + "/" +
                p.getManaPool().getAmountOfColor((byte)4) + "/" + p.getManaPool().getAmountOfColor((byte)8) + "/" + snow;
    }
    private static void trace(String mode, String step, Game g, Player p, Player q) {
        System.out.printf("TRACE tide-%s-%s|%d|%d/%d|%s|%s%n", mode, step, g.getStack().size(),
                p.getCardsIn(ZoneType.Command).stream().filter(c -> c.getName().matches("(High Tide|Bubbling Muck) [(][0-9]+[)]'s Effect")).count(),
                q.getCardsIn(ZoneType.Command).stream().filter(c -> c.getName().matches("(High Tide|Bubbling Muck) [(][0-9]+[)]'s Effect")).count(),
                pool(p), pool(q));
    }
    private static void tap(Card host, Player seat, String color) {
        var mana = host.getManaAbilities().stream().filter(sa -> color.equals(sa.getManaPart().getOrigProduced())).findFirst().orElseThrow();
        mana.setActivatingPlayer(seat);
        if (!((PlayerControllerAi)seat.getController()).playWithRollback(mana, sa -> {})) throw new AssertionError(host);
    }
    private static void cycleState(String step, Game g, Player p, Player q) {
        long tapped = p.getCardsIn(ZoneType.Battlefield).stream().filter(c -> c.isLand() && c.isTapped()).count();
        System.out.printf("TRACE tide-cycle-%s|%d|%d|%d|%d|%d|%d%n",step,g.getStack().size(),
                p.getManaPool().totalMana(),tapped,p.getCardsIn(ZoneType.Battlefield).stream().filter(Card::isCreature).count(),
                q.getCardsIn(ZoneType.Library).size(),q.getCardsIn(ZoneType.Hand).size());
    }

    static long cycle(CastingTrace t, boolean report) {
        Game g = t.initAndCreateGame();
        Player p = g.getPlayers().get(1), q = g.getPlayers().get(0);
        p.setTeam(1); q.setTeam(0); p.setLife(20,null); q.setLife(20,null);
        t.addCards("Island",8,p);
        for (int i=0;i<20;i++) t.addCardToZone("Plains",q,ZoneType.Library);
        var tide = t.addCardToZone("High Tide",p,ZoneType.Hand);
        var stroke = t.addCardToZone("Stroke of Genius",p,ZoneType.Hand);
        t.addCardToZone("Palinchron",p,ZoneType.Hand);
        g.getPhaseHandler().devModeSet(PhaseType.MAIN1,p); t.finishSpyAction(g);
        long start = System.nanoTime();
        if (!t.cast(tide,p,null)) throw new AssertionError("High Tide");
        t.finishStack(g);
        for (int round=0;round<3;round++) {
            for (Card c : p.getCardsIn(ZoneType.Battlefield)) if (c.isLand() && !c.isTapped()) tap(c,p,"U");
            if (report) cycleState("float-"+round,g,p,q);
            if (round==2) break;
            if (round==1) {
                var body = p.getCardsIn(ZoneType.Battlefield).stream().filter(Card::isCreature).findFirst().orElseThrow();
                var bounce = body.getSpellAbilities().stream().filter(sa -> sa.getApi()==forge.game.ability.ApiType.ChangeZone).findFirst().orElseThrow();
                bounce.setActivatingPlayer(p);
                if (!((PlayerControllerAi)p.getController()).playWithRollback(bounce, sa -> {})) throw new AssertionError("bounce");
                t.finishStack(g);
                if (report) cycleState("returned",g,p,q);
            }
            var creature = p.getCardsIn(ZoneType.Hand).stream().filter(Card::isCreature).findFirst().orElseThrow();
            if (!t.cast(creature,p,null)) throw new AssertionError("Palinchron");
            t.finishStack(g);
            if (report) cycleState("untap-"+round,g,p,q);
        }
        if (!t.cast(stroke,p,sa -> { sa.setXManaCostPaid(20); sa.getTargets().add(q); })) throw new AssertionError("Stroke");
        t.finishStack(g);
        long elapsed = System.nanoTime() - start;
        if (report) cycleState("drawn",g,p,q);
        if (!g.getStack().isEmpty() || p.getManaPool().totalMana()!=1 || q.getCardsIn(ZoneType.Hand).size()!=20
                || !q.getCardsIn(ZoneType.Library).isEmpty()) throw new AssertionError("incomplete High Tide cycle");
        return elapsed;
    }
    private static void dualSource(CastingTrace t) {
        Game g=t.initAndCreateGame();
        Player p=g.getPlayers().get(1), q=g.getPlayers().get(0);
        p.setTeam(1); q.setTeam(0); p.setLife(20,null); q.setLife(20,null);
        t.addCard("Island",p); t.addCardToZone("Plains",q,ZoneType.Library);
        g.getPhaseHandler().devModeSet(PhaseType.MAIN1,p); t.finishSpyAction(g);
        if (!t.cast(t.addCardToZone("High Tide",p,ZoneType.Hand),p,null)) throw new AssertionError("High Tide");
        t.finishStack(g);
        var dual=t.addCard("Tundra",p);
        var candidates=new java.util.ArrayList<forge.game.spellability.SpellAbility>();
        for (String name : List.of("Stroke of Genius","Palinchron")) candidates.add(t.addCardToZone(name,p,ZoneType.Hand).getFirstSpellAbility());
        candidates.addAll(dual.getManaAbilities());
        for (var sa : candidates) sa.setActivatingPlayer(p);
        for (int i=0;i<3;i++) {
            var step=forge.ai.simulation.LoopRunner.next(p,candidates,sa->true);
            System.out.printf("TRACE tide-dual-ability-%d|%s%n",i,step==null ? "none" : step.getManaPart().getOrigProduced());
            if (step!=null) for (int n=0;n<300;n++) RunawayLoop.note(p,step);
        }
    }

    private static void firstPlay(CastingTrace t, String mode, boolean secondMain, int opposingLibrary) {
        Game g=t.initAndCreateGame();
        Player p=g.getPlayers().get(1), q=g.getPlayers().get(0);
        p.setTeam(1); q.setTeam(0); p.setLife(20,null); q.setLife(20,null);
        for (String land : List.of("Plains","Island","Swamp","Mountain","Forest")) t.addCards(land,5,p);
        for (int i=0;i<20;i++) t.addCardToZone("Plains",p,ZoneType.Library);
        for (int i=0;i<opposingLibrary;i++) t.addCardToZone("Plains",q,ZoneType.Library);
        for (String spell : List.of("High Tide","Palinchron","Stroke of Genius")) t.addCardToZone(spell,p,ZoneType.Hand);
        g.AI_FLAT_MONTE_CARLO=true;
        g.getPhaseHandler().devModeSet(secondMain ? PhaseType.MAIN2 : PhaseType.MAIN1,p);
        t.finishSpyAction(g);
        var chosen=((PlayerControllerAi)p.getController()).chooseSpellAbilityToPlay();
        if (chosen==null || chosen.isEmpty()) throw new AssertionError(mode);
        var play=chosen.get(0);
        System.out.printf("TRACE tide-picker-%s|%s|%b%n",mode,play.getHostCard().getName(),play.getTargets().contains(q));
    }
    static void drum(CastingTrace t) {
        for (String mode : List.of("empty","opponent","tapped","sick","choose","two-short","two-paid")) {
            Game g = t.initAndCreateGame();
            Player p = g.getPlayers().get(1), q = g.getPlayers().get(0);
            p.setTeam(1); q.setTeam(0);
            g.getPhaseHandler().devModeSet(PhaseType.MAIN1,p);
            boolean two = mode.startsWith("two-");
            t.addCards("Springleaf Drum",two ? 2 : 1,p);
            if (mode.equals("choose") || mode.equals("two-paid")) t.addCard("Serra Angel",p);
            if (!mode.equals("empty")) {
                Card small = t.addCard("Grizzly Bears",mode.equals("opponent") ? q : p);
                small.setSickness(true);
                small.setTapped(mode.equals("tapped"));
            }
            Card spell = t.addCardToZone(two ? "Grizzly Bears" : "Shock",p,ZoneType.Hand);
            if (mode.equals("two-short")) {
                var source = p.getCardsIn(ZoneType.Battlefield).stream().filter(c->c.getName().equals("Springleaf Drum")).findFirst().orElseThrow();
                var mana = source.getManaAbilities().get(0);
                mana.setActivatingPlayer(p);
                if (!((PlayerControllerAi)p.getController()).playWithRollback(mana,null)) throw new AssertionError("floating Drum mana");
            }
            boolean played = t.cast(spell,p,sa -> { if (!two) sa.getTargets().add(q); });
            var board = p.getCardsIn(ZoneType.Battlefield);
            System.out.printf("TRACE drum-%s|%b|%d|%d|%d|%d%n",mode,played,g.getStack().size(),
                board.stream().filter(c->c.getName().equals("Springleaf Drum") && c.isTapped()).count(),
                board.stream().filter(c->c.getName().equals("Grizzly Bears") && c.isTapped()).count(),
                board.stream().filter(c->c.getName().equals("Serra Angel") && c.isTapped()).count());
        }
        Game g = t.initAndCreateGame();
        Player p = g.getPlayers().get(1), q = g.getPlayers().get(0);
        p.setTeam(1); q.setTeam(0);
        g.getPhaseHandler().devModeSet(PhaseType.MAIN2,p);
        String[] cards = {"Plains", "Momo, Friendly Flier", "Starfield Shepherd", "Springleaf Drum"};
        for (int i=0; i<20; i++) {
            t.addCardToZone(cards[i % cards.length],p,ZoneType.Library);
            t.addCardToZone("Mountain",q,ZoneType.Library);
        }
        t.addCards("Plains",4,p);
        t.addCard("Momo, Friendly Flier",p);
        Card drum = t.addCardToZone("Springleaf Drum",p,ZoneType.Hand);
        g.AI_FLAT_MONTE_CARLO = false;
        var choices = ((PlayerControllerAi)p.getController()).chooseSpellAbilityToPlay();
        System.out.printf("TRACE drum-heuristic|%b%n",choices != null && choices.stream().anyMatch(a -> a.getHostCard() == drum));
        for (String step : List.of("hand","play")) {
            if (step.equals("play")) {
                if (!t.cast(drum,p,null)) throw new AssertionError(step);
                t.finishStack(g);
            }
            var score = new forge.ai.simulation.GameStateEvaluator().getScoreForGameState(g,p);
            System.out.printf("TRACE drum-score-%s|%d|%d%n",step,score.value,score.availableValue);
        }
    }

    static void run(CastingTrace t) {
        drum(t);
        firstPlay(t,"before-combat-empty",false,0);
        firstPlay(t,"after-combat-empty",true,0);
        firstPlay(t,"before-combat-with-cards",false,20);
        dualSource(t);
        cycle(t,true);
        for (String mode : List.of("resolve", "copy", "counter", "two-casters", "mixed")) {
            Game g = t.initAndCreateGame();
            Player p = g.getPlayers().get(1), q = g.getPlayers().get(0);
            p.setTeam(1); q.setTeam(0); p.setLife(20,null); q.setLife(20,null);
            boolean mixed = mode.equals("mixed");
            t.addCard(mixed ? "Swamp" : "Island",p); t.addCards("Island",2,q);
            g.getPhaseHandler().devModeSet(PhaseType.MAIN1,p); t.finishSpyAction(g);
            if (!t.cast(t.addCardToZone(mixed ? "Bubbling Muck" : "High Tide",p,ZoneType.Hand),p,null)) throw new AssertionError(mode);
            t.finishSpyAction(g);
            trace(mode,"cast",g,p,q);
            if (mode.equals("copy") || mode.equals("counter")) {
                var spell = g.getStack().peekAbility();
                var response = mode.equals("copy") ? "Twincast" : "Counterspell";
                if (!t.cast(t.addCardToZone(response,q,ZoneType.Hand),q,sa -> sa.getTargets().add(spell))) throw new AssertionError(response);
                t.finishSpyAction(g); trace(mode,"response",g,p,q);
                g.getStack().resolveStack(); t.finishSpyAction(g); trace(mode,"response-resolved",g,p,q);
            }
            t.finishStack(g); trace(mode,"resolved",g,p,q);
            if (mode.equals("two-casters") || mixed) {
                if (!t.cast(t.addCardToZone("High Tide",q,ZoneType.Hand),q,null)) throw new AssertionError(mode);
                t.finishSpyAction(g); trace(mode,"second-cast",g,p,q);
                t.finishStack(g); trace(mode,"second-resolved",g,p,q);
            }
            Card dual = t.addCard("Tundra",p), snow = t.addCard("Snow-Covered Island",q), mountain = t.addCard("Mountain",q);
            t.finishSpyAction(g);
            tap(dual,p,"W"); trace(mode,"dual-white",g,p,q);
            tap(snow,q,"U"); trace(mode,"opposing-snow",g,p,q);
            tap(mountain,q,"R"); trace(mode,"mountain",g,p,q);
            if (mixed) {
                tap(t.addCard("Underground Sea",q),q,"B"); trace(mode,"both-types",g,p,q);
            }
            p.getManaPool().clearPool(false); q.getManaPool().clearPool(false);
            g.getEndOfTurn().executeUntil(); g.getCleanup().executeUntil(); t.finishSpyAction(g);
            trace(mode,"cleanup",g,p,q);
            tap(t.addCard("Island",p),p,"U"); trace(mode,"expired",g,p,q);
        }
    }
}
