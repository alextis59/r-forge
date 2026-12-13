package forge.ai;

import forge.game.Game;
import forge.game.ability.AbilityKey;
import forge.game.card.Card;
import forge.game.phase.PhaseType;
import forge.game.player.Player;
import forge.game.trigger.TriggerType;
import forge.game.zone.ZoneType;
import java.util.List;
import java.util.stream.Collectors;

final class FaceTrace {
    private static void delver(CastingTrace t, String top, boolean bounce) {
        Game g = t.initAndCreateGame();
        Player p = g.getPlayers().get(1), q = g.getPlayers().get(0);
        p.setTeam(1);
        q.setTeam(0);
        Card host = t.addCard("Delver of Secrets", p);
        if (!top.isEmpty()) t.addCardToZone(top, p, ZoneType.Library);
        t.addCard("Island", q);
        g.getPhaseHandler().devModeSet(PhaseType.UPKEEP, p);
        t.finishSpyAction(g);
        g.getTriggerHandler().runTrigger(TriggerType.Phase, AbilityKey.mapFromPlayer(p), false);
        t.finishSpyAction(g);
        for (String phase : List.of("trigger", "resolved")) {
            if (phase.equals("resolved")) {
                if (bounce && !t.cast(t.addCardToZone("Unsummon", q, ZoneType.Hand), q, sa -> sa.getTargets().add(host)))
                    throw new AssertionError("bounce Delver");
                t.finishStack(g);
            }
            String body = p.getCardsIn(ZoneType.Battlefield).isEmpty() ? "gone" : p.getCardsIn(ZoneType.Battlefield).getFirst().getName();
            System.out.printf("TRACE delver-%s-%b-%s|%s|%d|%d|%d%n", top, bounce, phase, body, p.getCardsIn(ZoneType.Library).size(), p.getCardsIn(ZoneType.Hand).size(), g.getStack().size());
        }
    }

    private static String body(Card c) {
        if (c == null || !c.isInPlay()) return "-";
        String face = c.isFaceDown() ? (c.getType().hasSubtype("Cyberman") ? "Cyberman" : "down") : c.getName();
        return face + "/" + c.getNetPower() + "/" + c.getNetToughness();
    }

    private static void faceChanges(CastingTrace t) {
        Game g = t.initAndCreateGame();
        Player p = g.getPlayers().get(1), q = g.getPlayers().get(0);
        p.setTeam(1); q.setTeam(0);
        p.setLife(20,null); q.setLife(20,null);
        t.addCards("Island",7,p);
        t.addCards("Mountain",11,p);
        Card bear = t.addCard("Grizzly Bears",p), delver = t.addCard("Delver of Secrets",p), ripper = t.addCard("Ruthless Ripper",q);
        g.getPhaseHandler().devModeSet(PhaseType.MAIN1,p);
        t.finishSpyAction(g);
        for (String name : List.of("Backslide", "Break Open", "Cyber Conversion", "Ixidron", "Showstopping Surprise")) {
            Card spell = t.addCardToZone(name,p,ZoneType.Hand);
            Card target = (name.equals("Cyber Conversion") || name.equals("Showstopping Surprise")) ? bear : ripper;
            if (!t.cast(spell,p,name.equals("Ixidron") ? null : sa -> sa.getTargets().add(target))) throw new AssertionError(name);
            for (String phase : List.of("cast","resolves","settled")) {
                if (phase.equals("resolves")) { g.getStack().resolveStack(); t.finishSpyAction(g); }
                if (phase.equals("settled")) t.finishStack(g);
                Card ixidron = p.getCreaturesInPlay().stream().filter(c -> c.getName().equals("Ixidron")).findFirst().orElse(null);
                System.out.printf("TRACE faces-%s-%s|%s|%s|%s|%s|%d|%d%n",name,phase,body(bear),body(delver),body(ripper),body(ixidron),p.getLife(),g.getStack().size());
            }
        }
    }

    private static void ponder(CastingTrace t) {
        Game g = t.initAndCreateGame();
        Player p = g.getPlayers().get(1), q = g.getPlayers().get(0);
        p.setTeam(1); q.setTeam(0);
        t.addCards("Island",5,p);
        t.addCard("Young Pyromancer",p);
        t.addCard("Talrand, Sky Summoner",p);
        for (String card : List.of("Island","Lightning Bolt","Storm Crow","Shock")) t.addCardToZone(card,p,ZoneType.Library);
        Card spell = t.addCardToZone("Ponder",p,ZoneType.Hand);
        g.getPhaseHandler().devModeSet(PhaseType.MAIN1,p);
        t.finishSpyAction(g);
        if (!t.cast(spell,p,null)) throw new AssertionError("Ponder");
        t.finishSpyAction(g);
        for (String phase : List.of("cast","tokens","resolved")) {
            if (phase.equals("tokens")) {
                while (g.getStack().size() > 1) { g.getStack().resolveStack(); t.finishSpyAction(g); }
            } else if (phase.equals("resolved")) t.finishStack(g);
            String library = p.getCardsIn(ZoneType.Library).stream().map(Card::getName).collect(Collectors.joining(","));
            String hand = p.getCardsIn(ZoneType.Hand).stream().map(Card::getName).collect(Collectors.joining(","));
            String tokens = p.getCreaturesInPlay().stream().filter(Card::isToken).map(c -> c.getNetPower()+"/"+c.getNetToughness()).sorted().collect(Collectors.joining(","));
            System.out.printf("TRACE ponder-%s|%s|%s|%s|%d%n",phase,library,hand,tokens,g.getStack().size());
        }
    }

    static void run(CastingTrace t) {
        for (String top : List.of("Lightning Bolt","Ponder","Grizzly Bears","")) delver(t,top,false);
        delver(t,"Lightning Bolt",true);
        faceChanges(t);
        ponder(t);
    }
}
