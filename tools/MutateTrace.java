package forge.ai;

import forge.game.Game;
import forge.game.card.Card;
import forge.game.keyword.Keyword;
import forge.game.phase.PhaseType;
import forge.game.player.Player;
import forge.game.spellability.SpellAbility;
import forge.game.zone.ZoneType;
import java.util.List;
import java.util.stream.Collectors;

final class MutateTrace {
    private static String names(Player p, ZoneType z) {
        return p.getCardsIn(z).stream().map(Card::getName).sorted().collect(Collectors.joining(","));
    }
    private static void trace(String mode, String step, Game game, Player p, Player q) {
        String creatures = p.getCreaturesInPlay().stream().map(c -> c.getName() + "/" + c.getNetPower()
            + "/" + c.getNetToughness() + "/" + c.getTimesMutated() + "/" + c.hasKeyword(Keyword.REACH)
            + "/" + c.hasKeyword(Keyword.FLYING)).sorted().collect(Collectors.joining(","));
        System.out.printf("TRACE mutate-%s-%s|%s|%d|%s|%s|%s|%s%n", mode, step, creatures,
            game.getStack().size(), names(p, ZoneType.Hand), names(p, ZoneType.Graveyard),
            names(q, ZoneType.Graveyard), names(p, ZoneType.Exile));
    }
    private static void cast(CastingTrace t, Player p, String spell, Card target) {
        Card c = t.addCardToZone(spell,p,ZoneType.Hand);
        var ability = c.getSpells().stream().filter(SpellAbility::isMutate).findFirst().orElseThrow();
        ability.setActivatingPlayer(p);
        if (!((PlayerControllerAi)p.getController()).playWithRollback(ability, sa -> {
            sa.resetTargets(); sa.getTargets().add(target);
        })) throw new AssertionError("cast " + spell);
    }
    static void run(CastingTrace t) {
        for (String mode : List.of("above", "below", "lost", "counter", "stifle", "twice", "bounce", "exile")) {
            Game game=t.initAndCreateGame();
            Player p=game.getPlayers().get(1), q=game.getPlayers().get(0);
            p.setTeam(1); q.setTeam(0);
            game.getPhaseHandler().devModeSet(PhaseType.MAIN1,p);
            t.addCards("Forest",7,p);
            t.addCards("Island",3,p);
            t.addCards("Island",2,q);
            t.addCard("Sol Ring",q);
            Card target=t.addCard(mode.equals("below") ? "Colossal Dreadmaw" : "Grizzly Bears",p);
            for (int i=0;i<5;i++) t.addCardToZone("Plains",p,ZoneType.Library);
            cast(t,p,"Gemrazer",target);
            trace(mode,"cast",game,p,q);
            if (mode.equals("lost")) game.getAction().moveToHand(target,null);
            if (mode.equals("counter")) {
                var spell=game.getStack().peekAbility();
                if (!t.cast(t.addCardToZone("Counterspell",q,ZoneType.Hand),q,sa->sa.getTargets().add(spell)))
                    throw new AssertionError("counter mutation");
                t.finishStack(game);
            } else {
                game.getStack().resolveStack(); t.finishSpyAction(game);
            }
            trace(mode,"merged",game,p,q);
            if(mode.equals("stifle")) {
                var trigger=game.getStack().peekAbility();
                if(!t.cast(t.addCardToZone("Stifle",q,ZoneType.Hand),q,sa->sa.getTargets().add(trigger)))
                    throw new AssertionError("counter trigger");
            }
            t.finishStack(game);
            if(mode.equals("twice")) {
                t.addCard("Mind Stone",q);
                cast(t,p,"Dreamtail Heron",p.getCreaturesInPlay().getFirst());
                game.getStack().resolveStack(); t.finishSpyAction(game);
                trace(mode,"second",game,p,q);
                t.finishStack(game);
            }
            if(mode.equals("bounce")) game.getAction().moveToHand(p.getCreaturesInPlay().getFirst(),null);
            if(mode.equals("exile")) game.getAction().exile(p.getCreaturesInPlay().getFirst(),null,null);
            t.finishSpyAction(game);
            trace(mode,"done",game,p,q);
        }
        for (String spell : List.of("Gemrazer", "Cubwarden", "Glowstone Recluse", "Vulpikeet", "Migratory Greathorn",
                "Insatiable Hemophage", "Chittering Harvester", "Majestic Auricorn", "Dirge Bat", "Trumpeting Gnarr")) {
            Game game=t.initAndCreateGame();
            Player p=game.getPlayers().get(1), q=game.getPlayers().get(0);
            p.setTeam(1); q.setTeam(0);
            p.setLife(20,null); q.setLife(20,null);
            game.getPhaseHandler().devModeSet(PhaseType.MAIN1,p);
            for (String land : List.of("Plains","Island","Swamp","Forest")) t.addCards(land,4,p);
            for (int i=0;i<5;i++) t.addCardToZone("Mountain",p,ZoneType.Library);
            t.addCard("Grizzly Bears",q);
            Card target=t.addCard("Young Wolf",p);
            cast(t,p,spell,target);
            game.getStack().resolveStack(); t.finishSpyAction(game);
            trace(spell,"trigger",game,p,q);
            t.finishStack(game);
            trace(spell,"resolved",game,p,q);
            System.out.printf("TRACE mutate-%s-outcome|%d/%d|%d|%d%n",spell,p.getLife(),q.getLife(),p.getCardsIn(ZoneType.Library).size(),
                p.getLandsInPlay().stream().filter(c->c.getName().equals("Mountain") && c.isTapped()).count());
            if (spell.equals("Gemrazer")) {
                t.addCards("Swamp",3,q);
                var victim = p.getCreaturesInPlay().getFirst();
                if (!t.cast(t.addCardToZone("Murder",q,ZoneType.Hand),q,sa->sa.getTargets().add(victim)))
                    throw new AssertionError("Murder");
                t.finishStack(game);
                trace(spell,"undying",game,p,q);
            }
        }
    }
}
