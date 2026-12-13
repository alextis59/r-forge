package forge.ai;

import forge.game.Game;
import forge.game.card.Card;
import forge.game.phase.PhaseType;
import forge.game.player.Player;
import forge.game.zone.ZoneType;
import java.util.List;

final class OmenTrace {
    private static String hand(Player p) {
        return String.join(",",p.getCardsIn(ZoneType.Hand).stream().map(Card::getName).sorted().toList());
    }

    private static void trace(String mode, String step, Game g, Player p, Player q) {
        Card top = g.getStack().isEmpty() ? null : g.getStack().peekAbility().getHostCard();
        var library = p.getCardsIn(ZoneType.Library);
        var grave = p.getCardsIn(ZoneType.Graveyard);
        System.out.printf("TRACE omen-%s-%s|%d|%s|%d|%d|%d|%s|%s|%s|%d/%d%n",mode,step,g.getStack().size(),
            top==null ? "" : top.getName(), top==null ? 0 : top.getCMC(),
            p.getCreaturesInPlay().size(),q.getCreaturesInPlay().size(),hand(p),hand(q),
            String.join(",",grave.stream().map(Card::getName).sorted().toList()),library.size(),
            library.stream().filter(c->c.getName().equals("Marang River Regent")).count());
    }

    static void run(CastingTrace t) {
        for (String mode : List.of("resolve","counter","remand","front","front-empty","two-copies")) {
            Game g=t.initAndCreateGame();
            Player p=g.getPlayers().get(1),q=g.getPlayers().get(0);
            p.setTeam(1);q.setTeam(0);
            g.getPhaseHandler().devModeSet(PhaseType.MAIN1,p);
            for (int i=0;i<10;i++) {t.addCardToZone("Forest",p,ZoneType.Library);t.addCardToZone("Island",q,ZoneType.Library);}
            t.addCards("Island",6,p);
            t.addCards("Island",2,q);
            if (mode.equals("front") || mode.equals("two-copies")) t.addCards("Grizzly Bears",3,q);
            if (mode.equals("two-copies")) {
                t.addCard("Mountain",p);
                Card target=t.addCard("Marang River Regent",p);
                Card spell=t.addCardToZone("Devastating Onslaught",p,ZoneType.Hand);
                spell.getFirstSpellAbility().setXManaCostPaid(2);
                if (!t.cast(spell,p,sa->{sa.setXManaCostPaid(2);sa.resetTargets();sa.getTargets().add(target);})) throw new AssertionError(mode);
            } else {
                Card c=t.addCardToZone("Marang River Regent",p,ZoneType.Hand);
                if (mode.startsWith("front")) {
                    if (!t.cast(c,p,sa->{})) throw new AssertionError(mode);
                } else {
                    var ability=c.getAllPossibleAbilities(p,false).stream().filter(a->a.isOmen()).findFirst().orElseThrow();
                    ability.setActivatingPlayer(p);
                    if (!((PlayerControllerAi)p.getController()).playWithRollback(ability,null)) throw new AssertionError(mode);
                }
            }
            trace(mode,"stack",g,p,q);
            if (mode.equals("counter") || mode.equals("remand")) {
                var spell=g.getStack().peekAbility();
                if (!t.cast(t.addCardToZone(mode.equals("counter")?"Counterspell":"Remand",q,ZoneType.Hand),q,sa->sa.getTargets().add(spell))) throw new AssertionError(mode);
            }
            t.finishStack(g);
            trace(mode,"done",g,p,q);
        }
        for (String mode : List.of("hit","lost","flyer","sorcery","front")) {
            Game g=t.initAndCreateGame();
            Player p=g.getPlayers().get(1),q=g.getPlayers().get(0);
            p.setTeam(1);q.setTeam(0);
            g.getPhaseHandler().devModeSet(mode.equals("sorcery") ? PhaseType.COMBAT_BEGIN : PhaseType.MAIN1, mode.equals("sorcery")?q:p);
            t.addCards("Mountain",2,p);t.addCards("Plains",6,p);
            for (int i=0;i<8;i++) t.addCardToZone("Plains",p,ZoneType.Library);
            Card target=t.addCard(mode.equals("flyer")?"Flying Men":"Grizzly Bears",q);
            Card c=t.addCardToZone("Twinmaw Stormbrood",p,ZoneType.Hand);
            var omen=c.getAllPossibleAbilities(p,false).stream().filter(a->a.isOmen()).findFirst();
            if (mode.equals("sorcery")) {
                System.out.printf("TRACE bite-sorcery|%b%n",omen.isPresent() && omen.get().canPlay());
                continue;
            }
            var ability=omen.orElseThrow();
            ability.setActivatingPlayer(p);
            if (mode.equals("front")) {
                if (!t.cast(c,p,sa->{})) throw new AssertionError(mode);
            } else if (mode.equals("flyer")) {
                System.out.printf("TRACE bite-%s|%b%n",mode, ability.canTarget(target));
                continue;
            } else {
                if (!((PlayerControllerAi)p.getController()).playWithRollback(ability,sa->{sa.resetTargets();sa.getTargets().add(target);})) throw new AssertionError(mode);
                if (mode.equals("lost")) g.getAction().moveToHand(target,null);
            }
            t.finishStack(g);
            System.out.printf("TRACE bite-%s|%d|%d|%d|%d|%d|%d%n",mode,p.getLife(),p.getCreaturesInPlay().size(),
                q.getCreaturesInPlay().size(),p.getCardsIn(ZoneType.Library).size(),p.getCardsIn(ZoneType.Graveyard).size(),q.getCardsIn(ZoneType.Hand).size());
        }
        for (String mode : List.of("first-main","second-main","opponent-end","own-end")) {
            Game g=t.initAndCreateGame();
            Player p=g.getPlayers().get(1),q=g.getPlayers().get(0);
            p.setTeam(1);q.setTeam(0);g.AI_FLAT_MONTE_CARLO=false;
            t.addCards("Island",4,p);
            for(int i=0;i<20;i++) t.addCardToZone("Forest",p,ZoneType.Library);
            t.addCardToZone("Marang River Regent",p,ZoneType.Hand);
            g.getPhaseHandler().devModeSet(mode.endsWith("end")?PhaseType.END_OF_TURN:mode.equals("first-main")?PhaseType.MAIN1:PhaseType.MAIN2, mode.equals("opponent-end")?q:p);
            t.finishSpyAction(g);
            var options=((PlayerControllerAi)p.getController()).chooseSpellAbilityToPlay();
            boolean chooseOmen=options!=null && options.stream().anyMatch(a->a.isOmen());
            System.out.printf("TRACE omen-ai-%s|%b%n",mode,chooseOmen);
        }
    }
}
