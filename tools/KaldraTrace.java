package forge.ai;

import forge.game.Game;
import forge.game.ability.ApiType;
import forge.game.card.Card;
import forge.game.keyword.Keyword;
import forge.game.phase.PhaseType;
import forge.game.player.Player;
import forge.game.zone.ZoneType;
import java.util.List;

final class KaldraTrace {
    private static void activate(Game g, Player p, Card source, ApiType api, Card target) {
        var ability = source.getSpellAbilities().stream().filter(a -> a.getApi() == api).findFirst().orElseThrow();
        ability.setActivatingPlayer(p);
        if (!((PlayerControllerAi)p.getController()).playWithRollback(ability, a -> {
            if (target != null) { a.resetTargets(); a.getTargets().add(target); }
        })) throw new AssertionError(source.getName());
    }

    private static void tokenState(String mode, String step, Game g, Player p, Player q) {
        var mine = p.getCardsIn(ZoneType.Battlefield);
        var avatars = mine.stream().filter(c -> c.isToken() && c.getName().equals("Kaldra")).toList();
        String stats = avatars.isEmpty() ? "-" : avatars.stream().map(c -> c.getNetPower() + "/" + c.getNetToughness()
            + "/" + c.hasKeyword(Keyword.FIRST_STRIKE) + "/" + c.hasKeyword(Keyword.TRAMPLE)
            + "/" + c.hasKeyword(Keyword.HASTE) + "/" + c.hasKeyword(Keyword.INDESTRUCTIBLE)).sorted().reduce((a,b) -> a + "," + b).orElseThrow();
        long equipped = mine.stream().filter(c -> avatars.contains(c.getAttachedTo())).count();
        long protectedGear = java.util.stream.Stream.concat(mine.stream(), q.getCardsIn(ZoneType.Battlefield).stream())
            .filter(c -> c.isEquipment() && c.hasKeyword(Keyword.INDESTRUCTIBLE)).count();
        System.out.printf("TRACE kaldra-token-%s-%s|%d|%d|%s|%d|%d%n", mode,step,avatars.size(),equipped,stats,protectedGear,g.getStack().size());
    }

    static void run(CastingTrace t) {
        for (String mode : List.of("all","missing","response","opponent","double","again")) {
            Game g = t.initAndCreateGame();
            Player p = g.getPlayers().get(1), q = g.getPlayers().get(0);
            p.setTeam(1); q.setTeam(0);
            Card helm = t.addCard("Helm of Kaldra",p);
            t.addCard("Sword of Kaldra",p);
            Card shield = mode.equals("missing") ? null : t.addCard("Shield of Kaldra",mode.equals("opponent") ? q : p);
            if (mode.equals("double")) t.addCard("Doubling Season",p);
            t.addCards("Plains",3,p);
            g.getPhaseHandler().devModeSet(PhaseType.MAIN1,p);
            t.finishSpyAction(g);
            tokenState(mode,"before",g,p,q);
            activate(g,p,helm,ApiType.Token,null);
            tokenState(mode,"activated",g,p,q);
            if (mode.equals("response")) g.getAction().moveToHand(shield,null);
            t.finishStack(g);
            tokenState(mode,"resolved",g,p,q);
            if (mode.equals("again")) {
                activate(g,p,helm,ApiType.Token,null);
                t.finishStack(g);
                tokenState(mode,"second",g,p,q);
            }
        }
        for (String mode : List.of("hit","left","sword-left","lethal","player")) {
            Game g = t.initAndCreateGame();
            Player p = g.getPlayers().get(1), q = g.getPlayers().get(0);
            p.setTeam(1); q.setTeam(0); q.setLife(20,null);
            Card gear = t.addCard("Sword of Kaldra",p), mage=t.addCard("Prodigal Pyromancer",p);
            Card victim=t.addCard(mode.equals("lethal") ? "Llanowar Elves" : "Darksteel Myr",q);
            mage.setSickness(false);
            gear.attachToEntity(mage,null);
            g.getPhaseHandler().devModeSet(PhaseType.MAIN1,p); t.finishSpyAction(g);
            if (mode.equals("player")) {
                var ping=mage.getSpellAbilities().stream().filter(a -> a.getApi()==ApiType.DealDamage).findFirst().orElseThrow();
                ping.setActivatingPlayer(p);
                if (!((PlayerControllerAi)p.getController()).playWithRollback(ping,a->{a.resetTargets();a.getTargets().add(q);})) throw new AssertionError(mode);
            } else activate(g,p,mage,ApiType.DealDamage,victim);
            for (String step : List.of("activated","dealt","response","resolved")) {
                if (step.equals("dealt")) { g.getStack().resolveStack(); t.finishSpyAction(g); }
                if (step.equals("response") && mode.equals("left")) g.getAction().moveToHand(victim,null);
                if (step.equals("response") && mode.equals("sword-left")) g.getAction().moveToHand(gear,null);
                if (step.equals("resolved")) t.finishStack(g);
                System.out.printf("TRACE kaldra-damage-%s-%s|%d|%d|%d|%d|%d|%d%n",mode,step,
                    q.getCardsIn(ZoneType.Battlefield).size(),q.getCardsIn(ZoneType.Hand).size(),q.getCardsIn(ZoneType.Graveyard).size(),q.getCardsIn(ZoneType.Exile).size(),q.getLife(),g.getStack().size());
            }
        }
        Game g=t.initAndCreateGame();
        Player p=g.getPlayers().get(1);
        Card wings=t.addCard("Cobbled Wings",p), bear=t.addCard("Grizzly Bears",p);
        Card squire=t.addCard("Squire",p), elemental=t.addCard("Thundercloud Elemental",p);
        t.addCards("Island",8,p);
        wings.attachToEntity(bear,null);
        g.getPhaseHandler().devModeSet(PhaseType.MAIN1,p);
        t.finishSpyAction(g);
        for (String stage : List.of("attached","grounded","same","moved","returned")) {
            if (stage.equals("grounded")) activate(g,p,elemental,ApiType.AnimateAll,null);
            if (List.of("same","moved","returned").contains(stage)) activate(g,p,wings,ApiType.Attach,stage.equals("moved") ? squire : bear);
            t.finishStack(g);
            System.out.printf("TRACE equipment-flight-%s|%b|%b|%b%n",stage,bear.hasKeyword(Keyword.FLYING),squire.hasKeyword(Keyword.FLYING),elemental.hasKeyword(Keyword.FLYING));
        }
    }
}
