package forge.ai;

import forge.game.Game;
import forge.game.ability.effects.CharmEffect;
import forge.game.card.Card;
import forge.game.card.CardUtil;
import forge.game.phase.PhaseType;
import forge.game.player.Player;
import forge.game.spellability.SpellAbility;
import forge.game.zone.ZoneType;
import java.util.ArrayList;
import java.util.List;

final class DimirTrace {
    private static String names(Player p, ZoneType z) {
        return String.join(",",p.getCardsIn(z).stream().map(Card::getName).sorted().toList());
    }

    private static void state(String mode, String step, Game g, Player p, Player q) {
        System.out.printf("TRACE dimir-%s-%s|%d|%d|%d|%s|%s|%s|%s|%s%n",mode,step,g.getStack().size(),
            q.getLife(),p.getCardsIn(ZoneType.Library).size(),names(p,ZoneType.Hand),names(p,ZoneType.Graveyard),
            names(q,ZoneType.Graveyard),names(q,ZoneType.Exile),
            String.join(",",q.getCreaturesInPlay().stream().map(c -> c.getName()+"="+c.getNetPower()+"/"+c.getNetToughness()).sorted().toList()));
    }

    private static void discardUnlessType(CastingTrace t) {
        String[][] cases = {
            {"cheapest","Winternight Stories","Grizzly Bears","Forest","Hill Giant"},
            {"two","Winternight Stories","Island","Island","Island"},
            {"identity","Thirst for Identity","Island","Llanowar Elves","Forest"},
            {"artifact","Thirst for Knowledge","Forest","Sol Ring","Island"},
            {"enchantment","Thirst for Meaning","Forest","Blood Moon","Island"},
            {"basic","Thirst for Discovery","Watery Grave","Forest","Sol Ring"},
            {"either-spell","Practical Research","Hill Giant","Shock","Divination","Island"},
            {"target","Compulsive Research","Forest","Air Elemental","Hill Giant"},
            {"target-short","Wrench Mind","Shock"},
            {"target-artifact","Wrench Mind","Shock","Sol Ring"}
        };
        for (String[] row : cases) {
            String mode=row[0], spell=row[1];
            boolean wrench=spell.equals("Wrench Mind"), targeted=mode.startsWith("target");
            Game g=t.initAndCreateGame();
            Player p=g.getPlayers().get(1), q=g.getPlayers().get(0);
            p.setTeam(1); q.setTeam(0);
            g.getPhaseHandler().devModeSet(PhaseType.MAIN1,p);
            t.addCards("Island",4,p); t.addCards("Swamp",2,p); t.addCard("Mountain",p);
            for (int i=2;i<row.length;i++)
                t.addCardToZone(row[i],targeted?q:p,wrench?ZoneType.Hand:ZoneType.Library);
            t.finishSpyAction(g);
            if (!t.cast(t.addCardToZone(spell,p,ZoneType.Hand),p,a->{if (targeted) a.getTargets().add(q);}))
                throw new AssertionError(mode);
            t.finishStack(g);
            System.out.printf("TRACE dimir-discard-%s|%s|%s|%s|%s%n",mode,names(p,ZoneType.Hand),
                names(p,ZoneType.Graveyard),names(q,ZoneType.Hand),names(q,ZoneType.Graveyard));
        }
    }

    private static void additionalCosts(CastingTrace t) {
        for (String mode : List.of("life","discard","walker","countered","lost","indestructible","axe-discard","axe-mana")) {
            boolean axe=mode.startsWith("axe"), discard=mode.endsWith("discard") || mode.equals("countered");
            Game g=t.initAndCreateGame();
            Player p=g.getPlayers().get(1), q=g.getPlayers().get(0);
            p.setTeam(1); q.setTeam(0); p.setLife(20,null);
            g.getPhaseHandler().devModeSet(PhaseType.MAIN1,p);
            t.addCards(axe?"Mountain":"Swamp",axe?6:2,p);
            t.addCards("Island",2,q);
            t.addCardToZone("Forest",p,ZoneType.Hand);
            Card victim=t.addCard(mode.equals("walker")?"Ajani, Mentor of Heroes":
                mode.equals("indestructible")?"Darksteel Myr":"Grizzly Bears",q);
            if (mode.equals("walker")) {
                var loyalty=forge.game.card.CounterEnumType.LOYALTY;
                victim.addCounterInternal(loyalty,4-victim.getCounters(loyalty),q,false,null,null);
            }
            t.finishSpyAction(g);
            var base=t.addCardToZone(axe?"Lightning Axe":"Bitter Triumph",p,ZoneType.Hand).getFirstSpellAbility();
            base.setActivatingPlayer(p);
            var sa=forge.game.GameActionUtil.getAdditionalCostSpell(base).stream().filter(a->
                a.getPayCosts().hasSpecificCostType(forge.game.cost.CostDiscard.class)==discard).findFirst().orElseThrow();
            if (!((PlayerControllerAi)p.getController()).playWithRollback(sa,a->a.getTargets().add(victim)))
                throw new AssertionError(mode);
            t.finishSpyAction(g);
            for (int step=0;step<2;step++) {
                if (step==1) {
                    if (mode.equals("lost")) g.getAction().moveToHand(victim,null);
                    if (mode.equals("countered")) {
                        var spell=g.getStack().peekAbility();
                        if (!t.cast(t.addCardToZone("Counterspell",q,ZoneType.Hand),q,a->a.getTargets().add(spell)))
                            throw new AssertionError(mode);
                    }
                    t.finishStack(g);
                }
                System.out.printf("TRACE dimir-cost-%s-%d|%d|%d|%d|%s|%s|%s|%s%n",mode,step,g.getStack().size(),
                    p.getLife(),p.getCardsIn(ZoneType.Battlefield).stream().filter(Card::isTapped).count(),
                    names(p,ZoneType.Hand),names(p,ZoneType.Graveyard),names(q,ZoneType.Graveyard),names(q,ZoneType.Hand));
            }
        }
    }

    private static void deceitPayments(CastingTrace t) {
        record Payment(String mode, int blue, int black, int other, boolean evoke) {}
        for (Payment pay : List.of(
                new Payment("blue", 2, 0, 4, false), new Payment("black", 0, 2, 4, false),
                new Payment("both", 2, 2, 2, false), new Payment("neither", 1, 1, 4, false),
                new Payment("evoke-blue", 2, 0, 0, true), new Payment("evoke-black", 0, 2, 0, true),
                new Payment("evoke-mixed", 1, 1, 0, true))) {
            Game g = t.initAndCreateGame();
            Player p = g.getPlayers().get(1), q = g.getPlayers().get(0);
            p.setTeam(1);
            q.setTeam(0);
            g.getPhaseHandler().devModeSet(PhaseType.MAIN1, p);
            t.addCards("Island", pay.blue(), p);
            t.addCards("Swamp", pay.black(), p);
            t.addCards("Wastes", pay.other(), p);
            t.addCard("Grizzly Bears", q);
            t.addCardToZone("Forest", q, ZoneType.Hand);
            t.addCardToZone("Air Elemental", q, ZoneType.Hand);
            Card deceit = t.addCardToZone("Deceit", p, ZoneType.Hand);
            t.finishSpyAction(g);
            var ability = deceit.getSpellAbilities().stream()
                    .filter(a -> a.isSpell() && a.isEvoke() == pay.evoke()).findFirst().orElseThrow();
            ability.setActivatingPlayer(p);
            if (!((PlayerControllerAi) p.getController()).playWithRollback(ability, null))
                throw new AssertionError(pay.mode());
            g.getStack().resolveStack();
            t.finishSpyAction(g);
            System.out.printf("TRACE dimir-deceit-%s-entered|%d%n", pay.mode(), g.getStack().size());
            t.finishStack(g);
            System.out.printf("TRACE dimir-deceit-%s-resolved|%s|%s|%s|%d%n", pay.mode(),
                    names(p, ZoneType.Graveyard), names(q, ZoneType.Hand), names(q, ZoneType.Graveyard),
                    q.getCardsIn(ZoneType.Battlefield).size());
        }
    }

    private static void cavernPayments(CastingTrace t) {
        record Case(String mode, String land, String type, String basic, String spell) {}
        for (Case c : List.of(
                new Case("colored", "Cavern of Souls", "Bear", "Mountain", "Grizzly Bears"),
                new Case("generic", "Cavern of Souls", "Bear", "Forest", "Grizzly Bears"),
                new Case("wrong", "Cavern of Souls", "Elf", "Mountain", "Grizzly Bears"),
                new Case("fallback", "Cavern of Souls", "Elf", "Forest", "Grizzly Bears"),
                new Case("colorless", "Cavern of Souls", "Bear", "Forest", "Grizzly Bears"),
                new Case("float", "Cavern of Souls", "Sliver", null, "Universal Automaton"),
                new Case("territory", "Unclaimed Territory", "Bear", "Mountain", "Grizzly Bears"),
                new Case("changeling", "Cavern of Souls", "Elf", null, "Changeling Outcast"),
                new Case("default", "Cavern of Souls", null, "Mountain", "Grizzly Bears"))) {
            Game g = t.initAndCreateGame();
            Player p = g.getPlayers().get(1), q = g.getPlayers().get(0);
            p.setTeam(1); q.setTeam(0);
            g.getPhaseHandler().devModeSet(PhaseType.MAIN1, p);
            t.addCards("Island", 2, q);
            if (c.basic() != null) t.addCard(c.basic(), p);
            Card target = t.addCardToZone(c.spell(), p, ZoneType.Hand);
            Card counter = t.addCardToZone("Counterspell", q, ZoneType.Hand);
            Card land = p.playLand(t.addCardToZone(c.land(), p, ZoneType.Hand), null);
            t.finishSpyAction(g);
            if (c.type() != null) land.setChosenType(c.type());
            System.out.printf("TRACE cavern-%s-choice|%s%n", c.mode(), land.getChosenType());
            if (c.mode().equals("colorless") || c.mode().equals("float")) {
                boolean colored = c.mode().equals("float");
                var ma = land.getManaAbilities().stream().filter(a -> a.hasParam("RestrictValid") == colored)
                        .findFirst().orElseThrow();
                ma.setActivatingPlayer(p);
                if (!((PlayerControllerAi)p.getController()).playWithRollback(ma, unused -> {}))
                    throw new AssertionError(c.mode());
                if (colored) g.getAction().moveToHand(land, null);
                t.finishSpyAction(g);
            }
            boolean cast = t.cast(target, p, null);
            System.out.printf("TRACE cavern-%s-cast|%b|%d|%d%n", c.mode(), cast,
                    g.getStack().size(), p.getManaPool().totalMana());
            if (!cast) continue;
            var spell = g.getStack().peekAbility();
            boolean counterable = spell.isCounterableBy(counter.getFirstSpellAbility());
            if (!t.cast(counter, q, a -> a.getTargets().add(spell))) throw new AssertionError(c.mode());
            t.finishStack(g);
            System.out.printf("TRACE cavern-%s-counter|%b|%s|%b%n", c.mode(), counterable,
                    names(p, ZoneType.Graveyard), p.getCreaturesInPlay().stream().anyMatch(b -> c.spell().equals(b.getName())));
        }
    }

    private static void collectEvidence(CastingTrace t) {
        for (String mode : List.of("decline", "collect", "counter", "copy", "empty", "insufficient", "land", "mixed")) {
            Game game = t.initAndCreateGame();
            Player p = game.getPlayers().get(1), q = game.getPlayers().get(0);
            p.setTeam(1); q.setTeam(0);
            game.getPhaseHandler().devModeSet(PhaseType.MAIN1, p);
            t.addCards("Swamp",5,p);
            t.addCards("Island",2,q);
            t.addCardToZone("Island",p,ZoneType.Graveyard);
            t.addCardToZone("Hill Giant",p,ZoneType.Graveyard);
            if (!mode.equals("insufficient")) t.addCardToZone("Grizzly Bears",p,ZoneType.Graveyard);
            t.addCard("Grizzly Bears",p);
            String matching = mode.equals("mixed") ? "Divination" : "Hill Giant";
            if (mode.equals("mixed")) { t.addCardToZone(matching,q,ZoneType.Graveyard); t.addCard("Grizzly Bears",q); }
            else if (mode.equals("land")) t.addCardToZone("Forest",q,ZoneType.Graveyard);
            else if (!mode.equals("empty")) t.addCard("Hill Giant",q);
            t.addCard("Darksteel Myr",q);
            for (String name : List.of(matching,matching,"Forest")) t.addCardToZone(name,q,ZoneType.Hand);
            for (String name : List.of("Plains","Plains",mode.equals("land") ? "Plains" : matching,"Plains","Plains")) t.addCardToZone(name,q,ZoneType.Library);
            t.finishSpyAction(game);
            var cast = t.addCardToZone("Deadly Cover-Up",p,ZoneType.Hand).getFirstSpellAbility();
            cast.setActivatingPlayer(p);
            var paid = forge.game.GameActionUtil.addOptionalCosts(cast,forge.game.GameActionUtil.getOptionalCostValues(cast));
            boolean canPay = ComputerUtilCost.canPayCost(paid,p,false);
            var chosen = canPay && !mode.equals("decline") ? paid : cast;
            if (!((PlayerControllerAi)p.getController()).playWithRollback(chosen,a->{})) throw new AssertionError(mode);
            t.finishSpyAction(game);
            for (String step : List.of("cast","done")) {
                if (step.equals("done")) {
                    if (mode.equals("counter") || mode.equals("copy")) {
                        var spell = game.getStack().peekAbility();
                        if (!t.cast(t.addCardToZone(mode.equals("copy") ? "Twincast" : "Counterspell",q,ZoneType.Hand),q,a->a.getTargets().add(spell))) throw new AssertionError(mode);
                    }
                    t.finishStack(game);
                }
                System.out.printf("TRACE evidence-%s-%s|%b|%d|%s|%s|%s|%s|%s|%s|%s%n",mode,step,canPay,game.getStack().size(),
                    names(p,ZoneType.Exile),names(p,ZoneType.Graveyard),names(q,ZoneType.Graveyard),names(q,ZoneType.Exile),
                    names(q,ZoneType.Hand),names(q,ZoneType.Library),String.join(",",q.getCreaturesInPlay().stream().map(Card::getName).sorted().toList()));
            }
        }
    }

    static void restrictedMana(CastingTrace t) {
        cavernPayments(t);
        for (String spell : List.of("Eldrazi Skyspawner", "Darksteel Myr")) {
            Game g = t.initAndCreateGame();
            Player p = g.getPlayers().get(1);
            g.getPhaseHandler().devModeSet(PhaseType.MAIN1, p);
            Card island = t.addCard("Island", p);
            Card temple = t.addCard("Eldrazi Temple", p);
            Card card = t.addCardToZone(spell, p, ZoneType.Hand);
            t.finishSpyAction(g);
            boolean cast = t.cast(card, p, null);
            System.out.printf("TRACE restricted-temple-%s|%b|%b|%b|%d%n",
                    spell, cast, island.isTapped(), temple.isTapped(), g.getStack().size());
        }
        for (String type : List.of("Dragon", "Elf")) {
            Game g = t.initAndCreateGame();
            Player p = g.getPlayers().get(1);
            g.getPhaseHandler().devModeSet(PhaseType.MAIN1, p);
            Card dragon = t.addCard("Shivan Dragon", p);
            Card land = p.playLand(t.addCardToZone("Secluded Courtyard", p, ZoneType.Hand), null);
            t.finishSpyAction(g);
            land.setChosenType(type);
            SpellAbility pump = dragon.getSpellAbilities().stream().filter(SpellAbility::isActivatedAbility)
                    .findFirst().orElseThrow();
            pump.setActivatingPlayer(p);
            boolean paid = ((PlayerControllerAi)p.getController()).playWithRollback(pump, a -> {});
            t.finishStack(g);
            System.out.printf("TRACE restricted-pump-%s|%b|%b|%d%n",
                    type, paid, land.isTapped(), dragon.getNetPower());
        }
        for (String type : List.of("Serpent", "Elf")) {
            Game g = t.initAndCreateGame();
            Player p = g.getPlayers().get(1);
            g.getPhaseHandler().devModeSet(PhaseType.MAIN1, p);
            Card serpent = t.addCardToZone("Striped Riverwinder", p, ZoneType.Hand);
            t.addCardToZone("Island", p, ZoneType.Library);
            Card land = p.playLand(t.addCardToZone("Secluded Courtyard", p, ZoneType.Hand), null);
            t.finishSpyAction(g);
            land.setChosenType(type);
            SpellAbility cycling = serpent.getSpellAbilities().stream().filter(SpellAbility::isCycling)
                    .findFirst().orElseThrow();
            cycling.setActivatingPlayer(p);
            boolean paid = ((PlayerControllerAi)p.getController()).playWithRollback(cycling, a -> {});
            t.finishStack(g);
            System.out.printf("TRACE restricted-cycle-%s|%b|%b|%s|%s%n",
                    type, paid, land.isTapped(), names(p, ZoneType.Hand), names(p, ZoneType.Graveyard));
        }
    }

    static void run(CastingTrace t) {
        collectEvidence(t);
        restrictedMana(t);
        deceitPayments(t);
        additionalCosts(t);
        discardUnlessType(t);
        for (String land : List.of("Shipwreck Marsh","Blackcleave Cliffs","Prairie Stream","Drowned Catacomb")) {
            for (int n=0;n<4;n++) {
                Game g=t.initAndCreateGame();
                Player p=g.getPlayers().get(1), q=g.getPlayers().get(0);
                g.getPhaseHandler().devModeSet(PhaseType.MAIN1,p);
                t.addCards("Island",4,q);
                t.addCard("Grizzly Bears",p);
                for (int i=0;i<n;i++) t.addCard(i==2?"Watery Grave":i==1?"Island":"Forest",p);
                Card c=t.addCardToZone(land,p,ZoneType.Hand);
                c=p.playLand(c,null);
                if (c==null) throw new AssertionError(land);
                System.out.printf("TRACE dimir-land-%s-%d|%b%n",land,n,c.isTapped());
            }
        }
        for (String other : List.of("none","Island","Swamp","Watery Grave","Shipwreck Marsh","Urborg, Tomb of Yawgmoth","Blood Moon")) {
            Game g=t.initAndCreateGame();
            Player p=g.getPlayers().get(1), q=g.getPlayers().get(0);
            g.getPhaseHandler().devModeSet(PhaseType.MAIN1,p);
            Card verge=t.addCard("Gloomlake Verge",p), orchard=t.addCard("Exotic Orchard",q);
            Card additional=other.equals("none") ? null : t.addCard(other,p);
            t.finishSpyAction(g);
            for (int i=0;i<2;i++) {
                if (i==1 && additional!=null) {
                    g.getAction().moveToHand(additional,null);
                    t.finishSpyAction(g);
                }
                List<String> legal=new ArrayList<>();
                for (var sa : verge.getManaAbilities()) {
                    sa.setActivatingPlayer(p);
                    if (sa.canPlay()) legal.add(sa.getManaPart().getOrigProduced());
                }
                var reflected=orchard.getManaAbilities().get(0);
                reflected.setActivatingPlayer(q);
                var colors=orchard.getType().hasSubtype("Mountain") ? java.util.Set.of("R") : CardUtil.getReflectableManaColors(reflected);
                System.out.printf("TRACE dimir-verge-%s-%d|%b|%b|%b|%b|%b%n",other,i,legal.contains("U"),legal.contains("B"),
                    legal.contains("R"),colors.contains(forge.card.MagicColor.Constant.BLUE),colors.contains(forge.card.MagicColor.Constant.BLACK));
            }
        }
        for (String mode : List.of("mill","mill-short","shrink","lost","counter","paid","exile","exile-empty-board","exile-empty-yard")) {
            Game g=t.initAndCreateGame();
            Player p=g.getPlayers().get(1), q=g.getPlayers().get(0);
            p.setTeam(1);q.setTeam(0);
            boolean counter=mode.equals("counter") || mode.equals("paid");
            g.getPhaseHandler().devModeSet(PhaseType.MAIN1,counter?q:p);
            t.addCards("Island",2,p);t.addCards("Swamp",2,p);
            var victim=mode.equals("exile-empty-board")?null:t.addCard("Grizzly Bears",q);
            if (mode.equals("exile")) t.addCard("Air Elemental",q);
            if (!mode.equals("exile-empty-yard")) t.addCardToZone("Plains",q,ZoneType.Graveyard);
            for (String name : (mode.equals("mill-short")?List.of("Forest","Island"):List.of("Forest","Island","Swamp","Mountain","Plains"))) t.addCardToZone(name,p,ZoneType.Library);
            t.finishSpyAction(g);
            if (mode.startsWith("exile")) {
                Card spell=t.addCardToZone("Strategic Betrayal",p,ZoneType.Hand);
                if (!t.cast(spell,p,sa->sa.getTargets().add(q))) throw new AssertionError(mode);
            } else {
                SpellAbility target=null;
                if (counter) {
                    t.addCards("Mountain",mode.equals("paid")?3:1,q);
                    if (!t.cast(t.addCardToZone("Shock",q,ZoneType.Hand),q,sa->sa.getTargets().add(q))) throw new AssertionError(mode);
                    target=g.getStack().peekAbility();
                }
                Card spell=t.addCardToZone("Theorix Charm",p,ZoneType.Hand);
                SpellAbility sa=spell.getFirstSpellAbility();
                sa.setActivatingPlayer(p);
                int index=counter?0:mode.startsWith("mill")?2:1;
                var api = switch (index) {
                    case 0 -> forge.game.ability.ApiType.Counter;
                    case 1 -> forge.game.ability.ApiType.Pump;
                    default -> forge.game.ability.ApiType.Mill;
                };
                var chosen=CharmEffect.makePossibleOptions(sa).stream().filter(a -> a.getApi()==api).findFirst().orElseThrow();
                sa.setChosenList(new ArrayList<>(List.of(chosen)));
                final var aimed=target;
                if (!((PlayerControllerAi)p.getController()).playWithRollback(sa,root->{
                    var action=root.getSubAbility();
                    if (index<2) {
                        action.resetTargets();
                        if (index==0) action.getTargets().add(aimed);
                        else action.getTargets().add(victim);
                    }
                })) throw new AssertionError(mode);
                if (mode.equals("lost")) g.getAction().moveToHand(victim,null);
            }
            state(mode,"cast",g,p,q);
            t.finishStack(g);
            state(mode,"done",g,p,q);
        }
        for (String mode : List.of("pay", "decline", "cost-dies", "lost-target", "countered",
                                  "melira", "solemnity", "doubling-season", "constrictor", "large")) {
            Game g=t.initAndCreateGame();
            Player p=g.getPlayers().get(1),q=g.getPlayers().get(0);
            p.setTeam(1);q.setTeam(0);
            g.getPhaseHandler().devModeSet(PhaseType.MAIN1,p);
            t.addCard("Swamp",p);
            Card cost=t.addCard(mode.equals("cost-dies") ? "Llanowar Elves" : mode.equals("constrictor") ? "Winding Constrictor" : "Grizzly Bears",p);
            if (mode.equals("melira")) t.addCard("Melira, Sylvok Outcast",p);
            if (mode.equals("solemnity")) t.addCard("Solemnity",q);
            if (mode.equals("doubling-season")) t.addCard("Doubling Season",p);
            t.addCards("Island",2,q);
            Card target=t.addCard(mode.equals("large")?"Hill Giant":"Grizzly Bears",q);
            t.finishSpyAction(g);
            var sa=t.addCardToZone("Requiting Hex",p,ZoneType.Hand).getFirstSpellAbility();
            sa.setActivatingPlayer(p);
            var options=forge.game.GameActionUtil.getOptionalCostValues(sa);
            var paid=forge.game.GameActionUtil.addOptionalCosts(sa,options);
            boolean canPay=forge.ai.ComputerUtilCost.canPayCost(paid,p,false) && !options.isEmpty();
            System.out.printf("TRACE dimir-blight-%s-legal|%b|%b%n",mode,sa.canTarget(target),canPay);
            if (mode.equals("large")) continue;
            if (canPay && !mode.equals("decline")) sa=paid;
            if (!((PlayerControllerAi)p.getController()).playWithRollback(sa,a->a.getTargets().add(target))) throw new AssertionError(mode);
            t.finishSpyAction(g);
            for (int step=0;step<2;step++) {
                if (step==1) {
                    if (mode.equals("lost-target")) g.getAction().moveToHand(target,null);
                    if (mode.equals("countered")) {
                        var spell=g.getStack().peekAbility();
                        if (!t.cast(t.addCardToZone("Counterspell",q,ZoneType.Hand),q,a->a.getTargets().add(spell))) throw new AssertionError(mode);
                    }
                    t.finishStack(g);
                }
                var body=p.getCreaturesInPlay().stream().filter(c->c.getName().equals(cost.getName())).findFirst();
                System.out.printf("TRACE dimir-blight-%s-%d|%d|%d|%d|%s|%s%n",mode,step,g.getStack().size(),p.getLife(),
                    body.map(c->c.getCounters(forge.game.card.CounterEnumType.M1M1)).orElse(-1),names(p,ZoneType.Graveyard),names(q,ZoneType.Graveyard));
            }
        }
    }
}
