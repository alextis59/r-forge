package forge.ai;

import forge.game.Game;
import forge.game.card.Card;
import forge.game.phase.PhaseType;
import forge.game.player.Player;
import forge.game.zone.ZoneType;
import java.nio.file.Files;
import java.nio.file.Path;
import java.util.List;

final class TargetedEntryTrace {
    private static void trace(String name, String step, Game game, Player p, Player q) {
        Card host = p.getCardsIn(ZoneType.Battlefield).stream().filter(c->c.getName().equals(name)).findFirst().orElse(null);
        Card bear = q.getCardsIn(ZoneType.Battlefield).stream().filter(Card::isCreature).findFirst().orElse(null);
        System.out.printf("TRACE targeted-entry-%s-%s|%d|%d,%d|%s|%s|%d,%d%n",name,step,game.getStack().size(),
            p.getLife(),q.getLife(),host==null?"gone":host.isTapped()?"tapped":"untapped",
            bear==null?"gone":Integer.toString(bear.getDamage()),p.getCardsIn(ZoneType.Graveyard).size(),q.getCardsIn(ZoneType.Graveyard).size());
    }

    private static void pumpState(String mode, String step, Game game, Player owner, String targetName) {
        Card target = owner.getCardsIn(ZoneType.Battlefield).stream()
                .filter(c -> c.getName().equals(targetName)).findFirst().orElse(null);
        System.out.printf("TRACE entry-pump-%s-%s|%d|%s|%s|%s%n", mode, step, game.getStack().size(),
                target == null ? "gone" : target.getNetPower() + "/" + target.getNetToughness(),
                target != null && target.hasKeyword("Deathtouch"), target != null && target.hasKeyword("Flying"));
    }

    private static void targetPumps(CastingTrace t) {
        for (String mode : List.of("stinger", "alone", "source-gone", "target-gone", "power", "flying", "curse")) {
            String name = switch (mode) {
                case "power" -> "Yeva's Forcemage";
                case "flying" -> "Welkin Guide";
                case "curse" -> "Blister Beetle";
                default -> "Blooming Stinger";
            };
            Game g = t.initAndCreateGame();
            Player p = g.getPlayers().get(1), q = g.getPlayers().get(0);
            p.setTeam(1); q.setTeam(0);
            p.setLife(20, null); q.setLife(20, null);
            t.fillLibrary(p, 4); t.fillLibrary(q, 4);
            t.addCards("Forest", 4, p);
            t.addCard("Plains", p); t.addCard("Swamp", p);
            Card opponent = t.addCard("Grizzly Bears", q);
            Card friend = mode.equals("alone") ? null : t.addCard("Hill Giant", p);
            Card subject = mode.equals("curse") || friend == null ? opponent : friend;
            Player owner = subject.getController();
            String subjectName = subject.getName();
            g.getPhaseHandler().devModeSet(PhaseType.MAIN1, p);
            t.finishSpyAction(g);
            if (!t.cast(t.addCardToZone(name, p, ZoneType.Hand), p, null)) throw new AssertionError(name);
            g.getStack().resolveStack();
            t.finishSpyAction(g);
            pumpState(mode, "entered", g, owner, subjectName);
            if (mode.equals("source-gone")) {
                Card host = p.getCardsIn(ZoneType.Battlefield).stream()
                        .filter(c -> c.getName().equals(name)).findFirst().orElseThrow();
                g.getAction().destroy(host, null, false, null);
            } else if (mode.equals("target-gone")) {
                g.getAction().destroy(subject, null, false, null);
            }
            t.finishSpyAction(g);
            t.finishStack(g);
            pumpState(mode, "resolved", g, owner, subjectName);
            g.getEndOfTurn().executeUntil();
            g.getCleanup().executeUntil();
            t.finishSpyAction(g);
            pumpState(mode, "cleanup", g, owner, subjectName);
        }
    }

    static void run(CastingTrace t, Path fixtures) throws Exception {
        targetPumps(t);
        for (String name : Files.readAllLines(fixtures)) {
            Game g=t.initAndCreateGame();
            Player p=g.getPlayers().get(1), q=g.getPlayers().get(0);
            p.setTeam(1);q.setTeam(0);p.setLife(20,null);q.setLife(20,null);
            t.fillLibrary(p,4);t.fillLibrary(q,4);
            for (String basic:List.of("Plains","Island","Swamp","Mountain","Forest")) t.addCards(basic,3,p);
            Card friend=t.addCard("Grizzly Bears",p);
            t.addCard("Grizzly Bears",q);
            Card host=t.addCardToZone(name,p,ZoneType.Hand);
            g.getPhaseHandler().devModeSet(PhaseType.MAIN1,p);t.finishSpyAction(g);
            if (host.isLand()) {
                p.playLand(host,null);
            } else {
                if (!t.cast(host,p,host.isAura()?sa->sa.getTargets().add(friend):null)) throw new AssertionError("entry cast: "+name);
                g.getStack().resolveStack();
            }
            t.finishSpyAction(g);
            trace(name,"entered",g,p,q);
            t.finishStack(g);
            trace(name,"resolved",g,p,q);
        }
    }
}
