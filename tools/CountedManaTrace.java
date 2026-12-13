package forge.ai;

import forge.game.Game;
import forge.game.card.Card;
import forge.game.phase.PhaseType;
import forge.game.player.Player;
import forge.game.zone.ZoneType;
import java.util.List;

final class CountedManaTrace {
    private static void trace(String mode, String step, Game g, Player p, Card host) {
        int colors = 0;
        for (byte bit : new byte[]{1,2,4,8,16,32}) if (p.getManaPool().getAmountOfColor(bit)>0) colors++;
        System.out.printf("TRACE counted-%s-%s|%b|%d|%d|%d%n",mode,step,host.isTapped(),p.getManaPool().totalMana(),colors,g.getStack().size());
    }
    private static void scenario(CastingTrace t,String name,List<String> others,boolean remove) {
        Game g=t.initAndCreateGame();
        Player p=g.getPlayers().get(1), q=g.getPlayers().get(0);
        p.setTeam(1); q.setTeam(0); p.setLife(20,null); q.setLife(20,null);
        var host=t.addCard(name,p);
        host.setSickness(false);
        for (String other:others) { t.addCard(other,p); t.addCard(other,q); }
        g.getPhaseHandler().devModeSet(PhaseType.MAIN1,p); t.finishSpyAction(g);
        String mode=name.replace(" ","-") + "-" + others.size() + (remove ? "-remove" : "");
        trace(mode,"ready",g,p,host);
        if (remove) {
            var victim=p.getCardsIn(ZoneType.Battlefield).stream().filter(c->c!=host && c.getName().equals(others.get(0))).findFirst().orElseThrow();
            g.getAction().moveToHand(victim,null); t.finishSpyAction(g);
        }
        var sa=host.getManaAbilities().stream().filter(a->"X".equals(a.getParam("Amount"))).findFirst().orElseThrow();
        sa.setActivatingPlayer(p);
        if (!((PlayerControllerAi)p.getController()).playWithRollback(sa,unused->{})) throw new AssertionError(mode);
        t.finishSpyAction(g); trace(mode,"mana",g,p,host);
    }
    private static void muck(CastingTrace t,int count) {
        Game g=t.initAndCreateGame();
        Player p=g.getPlayers().get(1), q=g.getPlayers().get(0);
        p.setTeam(1); q.setTeam(0); p.setLife(20,null); q.setLife(20,null);
        t.addCard("Swamp",p); t.addCard("Urborg, Tomb of Yawgmoth",q);
        Card academy=t.addCard("Tolarian Academy",q);
        for (int i=0;i<count;i++) t.addCard("Memnite",q);
        g.getPhaseHandler().devModeSet(PhaseType.MAIN1,p); t.finishSpyAction(g);
        if (!t.cast(t.addCardToZone("Bubbling Muck",p,ZoneType.Hand),p,null)) throw new AssertionError("Muck");
        t.finishStack(g);
        var ability=academy.getManaAbilities().stream().filter(a->"X".equals(a.getParam("Amount"))).findFirst().orElseThrow();
        ability.setActivatingPlayer(q);
        if (!((PlayerControllerAi)q.getController()).playWithRollback(ability,sa->{})) throw new AssertionError("Academy under Muck");
        t.finishSpyAction(g);
        System.out.printf("TRACE counted-academy-swamp-%d|%d/%d|%d%n",count,
                q.getManaPool().getAmountOfColor((byte)2),q.getManaPool().getAmountOfColor((byte)4),g.getStack().size());
    }

    static void run(CastingTrace t) {
        muck(t,0);
        muck(t,2);
        scenario(t,"Tolarian Academy",List.of(),false);
        scenario(t,"Tolarian Academy",List.of("Memnite","Ornithopter","Grizzly Bears"),true);
        scenario(t,"Gaea's Cradle",List.of("Memnite","Grizzly Bears"),false);
        scenario(t,"Circle of Dreams Druid",List.of("Grizzly Bears"),false);
        scenario(t,"Serra's Sanctum",List.of("Glorious Anthem","Sanctum Weaver"),true);
        scenario(t,"Sanctum Weaver",List.of("Glorious Anthem"),false);
        scenario(t,"Overgrown Battlement",List.of("Wall of Omens","Grizzly Bears"),false);
        scenario(t,"Powerstone Shard",List.of("Powerstone Shard","Memnite"),false);
        scenario(t,"Baldur's Gate",List.of("Plains","Plains","Azorius Guildgate","Simic Guildgate"),false);
        scenario(t,"Cabal Coffers",List.of("Plains","Plains","Swamp","Snow-Covered Swamp","Underground Sea"),false);
        scenario(t,"Cabal Stronghold",List.of("Plains","Plains","Plains","Swamp","Snow-Covered Swamp","Underground Sea"),false);
    }
}
