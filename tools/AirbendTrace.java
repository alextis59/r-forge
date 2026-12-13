package forge.ai;

import forge.game.Game;
import forge.game.card.Card;
import forge.game.phase.PhaseType;
import forge.game.player.Player;
import forge.game.zone.ZoneType;
import java.util.List;

final class AirbendTrace {
    private static void trace(String mode, String step, Game g, Player p, Player q) {
        long angels = q.getCardsIn(ZoneType.Battlefield).stream().filter(c -> c.getName().equals("Serra Angel")).count();
        long effects = q.getCardsIn(ZoneType.Command).stream().filter(c -> c.getName().startsWith("Airbend ")).count();
        long mana = q.getCardsIn(ZoneType.Battlefield).stream().filter(c -> c.isLand() && c.isTapped()).count();
        System.out.printf("TRACE airbend-%s-%s|%d|%d|%d|%d|%d|%d%n",mode,step,g.getStack().size(),angels,q.getCardsIn(ZoneType.Exile).size(),effects,mana,p.getCounters(forge.game.card.CounterEnumType.EXPERIENCE));
    }
    static void run(CastingTrace t) {
        for (String mode : List.of("two", "doc", "stifled", "lost", "source-left")) {
            Game g = t.initAndCreateGame();
            Player p = g.getPlayers().get(1), q = g.getPlayers().get(0);
            p.setTeam(1); q.setTeam(0);
            g.getPhaseHandler().devModeSet(PhaseType.MAIN1,p);
            for (Player player : List.of(p,q)) for (int i = 0; i < 10; i++) t.addCardToZone("Plains",player,ZoneType.Library);
            t.addCards("Plains",5,p);
            if (mode.equals("source-left")) t.addCard("Island",p);
            if (mode.equals("doc")) t.addCard("Doc Aurlock, Grizzled Genius",q);
            else t.addCards("Island",2,q);
            Card angel = t.addCard("Serra Angel",q);
            Card master = t.addCardToZone("Aang, Airbending Master",p,ZoneType.Hand);
            if (!t.cast(master,p,null)) throw new AssertionError(mode);
            g.getStack().resolveStack(); t.finishSpyAction(g);
            trace(mode,"entered",g,p,q);
            if (mode.equals("stifled")) {
                var cause = g.getStack().peekAbility();
                if (!t.cast(t.addCardToZone("Stifle",q,ZoneType.Hand),q,sa -> sa.getTargets().add(cause))) throw new AssertionError("Stifle");
            }
            if (mode.equals("lost")) g.getAction().moveToHand(angel,null);
            if (mode.equals("source-left")) {
                Card live = p.getCardsIn(ZoneType.Battlefield).stream().filter(c->c.getName().startsWith("Aang")).findFirst().orElseThrow();
                if (!t.cast(t.addCardToZone("Unsummon",p,ZoneType.Hand),p,sa -> sa.getTargets().add(live))) throw new AssertionError("bounce source");
            }
            t.finishStack(g);
            trace(mode,"settled",g,p,q);
            if (!q.getCardsIn(ZoneType.Exile).isEmpty()) {
                g.getPhaseHandler().devModeSet(PhaseType.MAIN1,q);
                Card c = q.getCardsIn(ZoneType.Exile).getFirst();
                var sa = c.getAllPossibleAbilities(q,false).stream().filter(a -> a.getMayPlay()!=null).findFirst().orElseThrow();
                sa.setActivatingPlayer(q);
                if (!((PlayerControllerAi)q.getController()).playWithRollback(sa,null)) throw new AssertionError("airbend cast " + mode);
                trace(mode,"recast",g,p,q);
                t.finishStack(g);
            }
            trace(mode,"done",g,p,q);
        }
        for (String mode : List.of("lesson", "lesson-fizzle", "reversal")) {
            Game g = t.initAndCreateGame();
            Player p = g.getPlayers().get(1), q = g.getPlayers().get(0);
            p.setTeam(1); q.setTeam(0);
            g.getPhaseHandler().devModeSet(PhaseType.MAIN1,p);
            for (int i=0; i<10; i++) t.addCardToZone("Plains",p,ZoneType.Library);
            t.addCards("Plains",3,p);
            boolean reversal = mode.equals("reversal");
            Player owner = reversal ? p : q;
            Card target = t.addCard(reversal ? "Grizzly Bears" : "Bonesplitter",owner);
            Card spell = t.addCardToZone(reversal ? "Airbender's Reversal" : "Airbending Lesson",p,ZoneType.Hand);
            if (reversal) {
                var base = spell.getFirstSpellAbility();
                base.setActivatingPlayer(p);
                var chosen = forge.game.ability.effects.CharmEffect.makePossibleOptions(base).stream()
                    .filter(option -> option.getApi() == forge.game.ability.ApiType.Airbend).findFirst().orElseThrow();
                base.setChosenList(new java.util.ArrayList<>(List.of(chosen)));
                if (!((PlayerControllerAi)p.getController()).playWithRollback(base,sa -> sa.getSubAbility().getTargets().add(target))) throw new AssertionError(mode);
            } else if (!t.cast(spell,p,sa -> sa.getTargets().add(target))) throw new AssertionError(mode);
            for (String step : List.of("cast","settled")) {
                if (step.equals("settled")) {
                    if (mode.equals("lesson-fizzle")) g.getAction().moveToHand(target,null);
                    t.finishStack(g);
                }
                System.out.printf("TRACE airbend-%s-%s|%d|%d|%d|%d|%d%n",mode,step,g.getStack().size(),
                    p.getCardsIn(ZoneType.Hand).size(),owner.getCardsIn(ZoneType.Exile).size(),
                    owner.getCardsIn(ZoneType.Command).stream().filter(c->c.getName().startsWith("Airbend ")).count(),p.getCardsIn(ZoneType.Library).size());
            }
        }
        for (boolean rescue : List.of(false, true)) {
            Game g = t.initAndCreateGame();
            Player caster = g.getPlayers().get(1), active = g.getPlayers().get(0);
            caster.setTeam(1); active.setTeam(0);
            g.getPhaseHandler().devModeSet(PhaseType.COMBAT_DECLARE_ATTACKERS,active);
            t.addCards("Plains",3,caster);
            Card attacker = t.addCard("Grizzly Bears",active), stayed = t.addCard("Serra Angel",active);
            attacker.setSickness(false);
            var combat = new forge.game.combat.Combat(active);
            combat.addAttacker(attacker,caster);
            g.getPhaseHandler().setCombat(combat);
            Card spell = t.addCardToZone("Airbender's Reversal",caster,ZoneType.Hand);
            var base = spell.getFirstSpellAbility();
            base.setActivatingPlayer(caster);
            var chosen = forge.game.ability.effects.CharmEffect.makePossibleOptions(base).stream()
                .filter(option -> option.getApi() == forge.game.ability.ApiType.Destroy).findFirst().orElseThrow();
            System.out.printf("TRACE airbend-attacker-%b-targets|%b|%b%n",rescue,chosen.canTarget(attacker),chosen.canTarget(stayed));
            base.setChosenList(new java.util.ArrayList<>(List.of(chosen)));
            if (!((PlayerControllerAi)caster.getController()).playWithRollback(base,sa -> sa.getSubAbility().getTargets().add(attacker))) throw new AssertionError("Reversal on attacker");
            if (rescue) g.getAction().moveToHand(attacker,null);
            t.finishStack(g);
            System.out.printf("TRACE airbend-attacker-%b-done|%d|%d|%d%n",rescue,
                active.getCardsIn(ZoneType.Graveyard).size(),active.getCardsIn(ZoneType.Hand).size(),active.getCardsIn(ZoneType.Battlefield).size());
        }
        for (String extra : List.of("Bonesplitter", "Llanowar Elves", "Cancel")) {
            Game g = t.initAndCreateGame();
            Player p = g.getPlayers().get(1);
            g.getPhaseHandler().devModeSet(PhaseType.MAIN1,p);
            t.addCards("Plains",3,p);
            Card anvil = t.addCardToZone("Semblance Anvil",p,ZoneType.Hand);
            for (String name : List.of("Serra Angel","Shock",extra,"Island"))
                t.addCardToZone(name,p,ZoneType.Hand);
            if (!t.cast(anvil,p,null)) throw new AssertionError("casting Anvil");
            t.finishStack(g);
            System.out.printf("TRACE airbend-imprint-%s|%s|%d%n",extra,
                p.getCardsIn(ZoneType.Exile).stream().map(Card::getName).findFirst().orElse("none"),
                p.getCardsIn(ZoneType.Hand).size());
        }
        for (String mode : List.of("loop", "no-doc", "monument")) {
            Game g = t.initAndCreateGame();
            g.AI_FLAT_MONTE_CARLO = true;
            g.AI_TIMEOUT = 10;
            Player p = g.getPlayers().get(1), q = g.getPlayers().get(0);
            p.setTeam(0); q.setTeam(1);
            String[] cards = mode.equals("monument")
                    ? new String[]{"Forest","Plains","Island","Aang, Swift Savior","Appa, Steadfast Guardian","Doc Aurlock, Grizzled Genius","Bontu's Monument"}
                    : new String[]{"Forest","Plains","Island","Llanowar Elves","Aang, Swift Savior","Appa, Steadfast Guardian","Doc Aurlock, Grizzled Genius"};
            for (int i=0; i<20; i++) {
                t.addCardToZone(cards[i % cards.length],p,ZoneType.Library);
                t.addCardToZone("Mountain",q,ZoneType.Library);
            }
            for (String name : List.of("Plains","Island","Forest")) t.addCard(name,p);
            if (!mode.equals("no-doc")) t.addCard("Doc Aurlock, Grizzled Genius",p);
            t.addCard("Appa, Steadfast Guardian",p);
            if (mode.equals("monument")) t.addCard("Bontu's Monument",p);
            t.addCardToZone("Aang, Swift Savior",p,ZoneType.Hand);
            g.getPhaseHandler().devModeSet(PhaseType.MAIN1,p);
            g.getAction().checkStateEffects(true);
            for (int i=0; i<600 && !g.isGameOver() && !g.getPhaseHandler().is(PhaseType.END_OF_TURN) && g.getPhaseHandler().getPlayerTurn()==p; i++) {
                g.getPhaseHandler().mainLoopStep();
            }
            long tokens = p.getCardsIn(ZoneType.Battlefield).stream().filter(Card::isToken).count();
            long appa = p.getCardsIn(ZoneType.Battlefield).stream().filter(c->c.getName().startsWith("Appa")).count();
            long aang = p.getCardsIn(ZoneType.Battlefield).stream().filter(c->c.getName().startsWith("Aang")).count();
            System.out.printf("TRACE airbend-turn-%s|%d|%d|%d|%d|%d%n",mode,tokens,appa,aang,q.getLife(),p.getCardsIn(ZoneType.Hand).size());
        }
    }
}
