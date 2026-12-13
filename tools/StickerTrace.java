package forge.ai;

import forge.StaticData;
import forge.game.Game;
import forge.game.card.Card;
import forge.game.card.CounterEnumType;
import forge.game.card.sticker.StickerSheet;
import forge.game.phase.PhaseType;
import forge.game.player.Player;
import forge.game.zone.ZoneType;
import java.util.TreeMap;

final class StickerTrace {
    private static void wordState(String phase, String name, Game g, Player p, Card card) {
        System.out.printf("TRACE sticker-word-%s-%s|%s|%d|%d|%d|%d|%d|%d|%d%n",
            name, phase, card.getName(), card.getStickers().size(), card.getCounters(CounterEnumType.P1P1),
            p.getManaPool().getAmountOfColor(forge.card.MagicColor.RED), p.getLife(),
            p.getCardsIn(ZoneType.Hand).size(), p.getCardsIn(ZoneType.Library).size(), g.getStack().size());
    }

    private static void words(CastingTrace t, String name, String land) {
        words(t, name, land, PhaseType.MAIN1);
    }

    private static void words(CastingTrace t, String name, String land, PhaseType phase) {
        Game g = t.initAndCreateGame();
        Player p = g.getPlayers().get(1);
        p.setLife(20, null);
        p.setTeam(1);
        g.getPlayers().get(0).setTeam(0);
        Card sheet = Card.fromPaperCard(StaticData.instance().getVariantCards().getCard("Eldrazi Guacamole Tightrope"), p);
        p.getZone(ZoneType.StickerSheets).add(sheet);
        t.addCards(land, 6, p);
        for (int i = 0; i < 7; i++) t.addCardToZone("Forest", p, ZoneType.Library);
        Card hand = t.addCardToZone(name, p, ZoneType.Hand);
        g.getPhaseHandler().devModeSet(phase, p);
        t.finishSpyAction(g);
        if (phase == PhaseType.MAIN2) name += "-main2";
        wordState("hand", name, g, p, hand);
        var spell = hand.getFirstSpellAbility();
        spell.setActivatingPlayer(p);
        if (!((PlayerControllerAi)p.getController()).playWithRollback(spell, null)) throw new AssertionError(name);
        wordState("cast", name, g, p, g.getStack().peekAbility().getHostCard());
        g.getStack().resolveStack();
        t.finishSpyAction(g);
        Card host = p.getCardsIn(ZoneType.Battlefield).stream().filter(c -> c.getId() == hand.getId()).findFirst().orElseThrow();
        wordState("enters", name, g, p, host);
        t.finishStack(g);
        wordState("resolved", name, g, p, host);
        Card bounced = g.getAction().moveToHand(host, null);
        t.finishSpyAction(g);
        wordState("bounced", name, g, p, bounced);
    }

    private static void chooseLetter(CastingTrace t) {
        Game g = t.initAndCreateGame();
        Player p = g.getPlayers().get(1), q = g.getPlayers().get(0);
        p.setTeam(1);
        q.setTeam(0);
        Card host = t.addCard("_____ _____ Rocketship", p);
        t.addCard("Grizzly Bears", p);
        Card sheet = Card.fromPaperCard(StaticData.instance().getVariantCards().getCard("Eldrazi Guacamole Tightrope"), p);
        p.getZone(ZoneType.StickerSheets).add(sheet);
        for (String word : java.util.List.of("Guacamole", "Eldrazi")) {
            var sticker = StickerSheet.getStickers(sheet).stream().filter(s -> s.getDescription().equals(word)).findFirst().orElseThrow();
            host.addSticker(new forge.game.card.sticker.AppliedSticker(sticker, g.getNextTimestamp(), 0));
        }
        g.getPhaseHandler().devModeSet(PhaseType.MAIN1, p);
        t.finishSpyAction(g);
        var crew = host.getSpellAbilities().stream().filter(a -> a.isActivatedAbility() && !a.isManaAbility()).findFirst().orElseThrow();
        crew.setActivatingPlayer(p);
        if (!((PlayerControllerAi)p.getController()).playWithRollback(crew, null)) throw new AssertionError("crew Rocketship");
        t.finishStack(g);
        g.getPhaseHandler().devModeSet(PhaseType.COMBAT_DECLARE_ATTACKERS, p);
        var combat = new forge.game.combat.Combat(p);
        g.getPhaseHandler().setCombat(combat);
        combat.addAttacker(host, q);
        host.setTapped(true);
        forge.game.combat.CombatUtil.checkDeclaredAttacker(g, host, combat, true);
        t.finishSpyAction(g);
        for (String phase : java.util.List.of("attacks", "resolved")) {
            if (phase.equals("resolved")) t.finishStack(g);
            String letter = host.getChosenType();
            System.out.printf("TRACE sticker-letter-%s|%s|%s|%d/%d|%d%n", phase, host.getName(),
                letter == null ? "" : letter, host.getNetPower(), host.getNetToughness(), g.getStack().size());
        }
    }
    private static void state(String label, Game g, Player p, Card target) {
        System.out.printf("TRACE sticker-play-%s|%s|%d/%d|%d|%d|%d|%d|%d%n", label,
            target.getName(), target.getNetPower(), target.getNetToughness(), target.getStickers().size(),
            p.getCounters(CounterEnumType.TICKET), StickerSheet.getAvailableStickers(p).size(), g.getStack().size(),p.getLife());
    }
    private static void attack(CastingTrace t) {
        Game g=t.initAndCreateGame();
        Player p=g.getPlayers().get(1), q=g.getPlayers().get(0);
        p.setTeam(1);q.setTeam(0);
        Card sheet=Card.fromPaperCard(StaticData.instance().getVariantCards().getCard("Unhinged Beast Hunt"),p);
        p.getZone(ZoneType.StickerSheets).add(sheet);
        Card source=t.addCard("Grizzly Bears",p);
        var sticker=StickerSheet.getStickers(sheet).stream().filter(s->s.getSlot().equals("STK8")).findFirst().orElseThrow();
        source.addSticker(new forge.game.card.sticker.AppliedSticker(sticker,g.getNextTimestamp()));
        Card match=t.addCard("Squire",q), other=t.addCard("Hill Giant",q);
        g.getPhaseHandler().devModeSet(PhaseType.COMBAT_DECLARE_ATTACKERS,p);
        var combat=new forge.game.combat.Combat(p);
        g.getPhaseHandler().setCombat(combat); t.finishSpyAction(g);
        for (String phase:java.util.List.of("before","attack","resolved")) {
            if (phase.equals("attack")) {
                combat.addAttacker(source,q);source.setTapped(true);
                forge.game.combat.CombatUtil.checkDeclaredAttacker(g,source,combat,true);t.finishSpyAction(g);
            } else if (phase.equals("resolved")) t.finishStack(g);
            System.out.printf("TRACE sticker-attack-%s|%b|%b|%b|%d%n",phase,source.isTapped(),match.isTapped(),other.isTapped(),g.getStack().size());
        }
    }
    private static void ptSticker(Game g, Card sheet, String slot, Card host) {
        var sticker = StickerSheet.getStickers(sheet).stream()
                .filter(s -> s.getSlot().equals(slot)).findFirst().orElseThrow();
        host.addSticker(new forge.game.card.sticker.AppliedSticker(sticker, g.getNextTimestamp()));
    }

    private static void ambassador(CastingTrace t) {
        for (String mode : java.util.List.of("none", "response", "lost", "opponent", "departed", "timestamp")) {
            Game g = t.initAndCreateGame();
            Player p = g.getPlayers().get(1), q = g.getPlayers().get(0);
            Player active = mode.equals("opponent") ? q : p;
            Card sheet = Card.fromPaperCard(StaticData.instance().getVariantCards().getCard("Eldrazi Guacamole Tightrope"), p);
            p.getZone(ZoneType.StickerSheets).add(sheet);
            Card amb = t.addCard("Ambassador Blorpityblorpboop", p);
            Card rock = t.addCard("Sol Ring", p);
            Card other = t.addCard("Grizzly Bears", q);
            Card theirs = Card.fromPaperCard(StaticData.instance().getVariantCards().getCard("Eldrazi Guacamole Tightrope"), q);
            q.getZone(ZoneType.StickerSheets).add(theirs);
            ptSticker(g, theirs, "STK10", other);
            if (!mode.equals("none") && !mode.equals("response")) ptSticker(g, sheet, "STK10", rock);
            if (mode.equals("opponent")) ptSticker(g, sheet, "STK9", rock);
            g.getPhaseHandler().devModeSet(PhaseType.COMBAT_BEGIN, active);
            t.finishSpyAction(g);
            for (String stage : java.util.List.of("start", "trigger", "response", "resolved", "later")) {
                if (stage.equals("trigger")) {
                    g.getTriggerHandler().runTrigger(forge.game.trigger.TriggerType.Phase,
                            forge.game.ability.AbilityKey.mapFromPlayer(active), false);
                    t.finishSpyAction(g);
                } else if (stage.equals("response")) {
                    if (mode.equals("response")) ptSticker(g, sheet, "STK10", rock);
                    if (mode.equals("lost")) g.getAction().moveToHand(rock, null);
                    if (mode.equals("departed")) g.getAction().moveToHand(amb, null);
                    t.finishSpyAction(g);
                } else if (stage.equals("resolved")) {
                    t.finishStack(g);
                } else if (stage.equals("later")) {
                    if (mode.equals("timestamp")) ptSticker(g, sheet, "STK9", amb);
                    else if (rock.isInPlay()) g.getAction().moveToHand(rock, null);
                    t.finishSpyAction(g);
                }
                Card body = p.getCardsIn(ZoneType.Battlefield).stream().filter(c -> c.getId() == amb.getId()).findFirst().orElse(null);
                String stats = body == null ? "-" : body.getNetPower() + "/" + body.getNetToughness();
                System.out.printf("TRACE sticker-ambassador-%s-%s|%s|%d%n", mode, stage, stats, g.getStack().size());
            }
        }
    }

    private static void landStats(CastingTrace t) {
        Game g = t.initAndCreateGame();
        Player p = g.getPlayers().get(1);
        t.addCards("Island", 7, p);
        t.addCard("Forest", p);
        Card land = t.addCard("Mutavault", p);
        Card limb = t.addCardToZone("Life and Limb", p, ZoneType.Hand);
        Card sheet = Card.fromPaperCard(StaticData.instance().getVariantCards().getCard("Eldrazi Guacamole Tightrope"), p);
        p.getZone(ZoneType.StickerSheets).add(sheet);
        g.getPhaseHandler().devModeSet(PhaseType.MAIN1, p);
        t.finishSpyAction(g);
        for (String step : java.util.List.of("sticker", "animate", "later-sticker", "limb", "animate-again", "grave")) {
            switch (step) {
                case "sticker" -> ptSticker(g, sheet, "STK10", land);
                case "animate", "animate-again" -> {
                    var ability = land.getSpellAbilities().stream().filter(sa -> sa.isActivatedAbility() && !sa.isManaAbility()).findFirst().orElseThrow();
                    ability.setActivatingPlayer(p);
                    if (!((PlayerControllerAi)p.getController()).playWithRollback(ability, a -> {})) throw new AssertionError(step);
                }
                case "later-sticker" -> ptSticker(g, sheet, "STK9", land);
                case "limb" -> { if (!t.cast(limb, p, null)) throw new AssertionError(step); }
                case "grave" -> land = g.getAction().moveToGraveyard(land, null);
                default -> throw new AssertionError(step);
            }
            t.finishSpyAction(g);
            t.finishStack(g);
            String pt = land.isCreature() ? land.getNetPower() + "/" + land.getNetToughness() : "-";
            System.out.printf("TRACE sticker-land-%s|%s|%d%n", step, pt, land.getStickers().size());
        }
    }

    private static void powerDamage(CastingTrace t) {
        for (String mode : java.util.List.of("none", "sheet", "weak", "touch", "lose-source", "lose-target", "lose-both", "pump", "counter", "walker")) {
            Game g = t.initAndCreateGame();
            Player p = g.getPlayers().get(1), q = g.getPlayers().get(0);
            p.setTeam(1); q.setTeam(0); p.setLife(20, null); q.setLife(20, null);
            t.addCards("Forest", 4, p);
            String name = switch (mode) {
                case "pump" -> "Clear Shot";
                case "counter" -> "Hunter's Edge";
                case "walker" -> "Bite Down";
                default -> "Finishing Move";
            };
            Card mine = t.addCard(mode.equals("touch") ? "Vampire Nighthawk" : "Grizzly Bears", p);
            Card target = t.addCard(switch (mode) {
                case "walker" -> "Jace Beleren";
                case "weak", "touch" -> "Colossal Dreadmaw";
                case "pump", "counter" -> "Hill Giant";
                default -> "Grizzly Bears";
            }, q);
            if (mode.equals("walker")) target.setCounters(CounterEnumType.LOYALTY, 3);
            if (mode.equals("sheet")) {
                Card sheet = Card.fromPaperCard(StaticData.instance().getVariantCards().getCard("Eldrazi Guacamole Tightrope"), p);
                p.getZone(ZoneType.StickerSheets).add(sheet);
                p.setCounters(CounterEnumType.TICKET, 1, p, false);
            }
            Card hand = t.addCardToZone(name, p, ZoneType.Hand);
            g.getPhaseHandler().devModeSet(PhaseType.MAIN2, p);
            t.finishSpyAction(g);
            var ability = hand.getFirstSpellAbility();
            ability.setActivatingPlayer(p);
            boolean willing = SpellApiToAi.Converter.get(ability).canPlayWithSubs(p, ability).willingToPlay();
            System.out.printf("TRACE sticker-damage-%s-willing|%b%n", mode, willing);
            if (!t.cast(hand, p, root -> {
                root.resetTargets(); root.getTargets().add(mine);
                var damage = root.findSubAbilityByType(forge.game.ability.ApiType.DealDamage);
                damage.resetTargets(); damage.getTargets().add(target);
            })) throw new AssertionError(name);
            for (String step : java.util.List.of("cast", "response", "resolved")) {
                if (step.equals("response")) {
                    if (mode.equals("lose-source") || mode.equals("lose-both")) g.getAction().moveToHand(mine, null);
                    if (mode.equals("lose-target") || mode.equals("lose-both")) g.getAction().moveToHand(target, null);
                } else if (step.equals("resolved")) t.finishStack(g);
                t.finishSpyAction(g);
                String source = mine.isInPlay() ? mine.getNetPower() + "/" + mine.getNetToughness() + "/" + mine.getStickers().size() : "-";
                String hit = target.isInPlay() ? target.getDamage() + "/" + target.getCounters(CounterEnumType.LOYALTY) : "-";
                System.out.printf("TRACE sticker-damage-%s-%s|%s|%s|%d|%d|%d%n", mode, step, source, hit, p.getLife(), p.getCounters(CounterEnumType.TICKET), g.getStack().size());
            }
        }
    }

    private static void sharedAbilities(CastingTrace t) {
        Game g = t.initAndCreateGame();
        Player p = g.getPlayers().get(1);
        Card pins = t.addCard("Pin Collection", p);
        Card bear = t.addCard("Grizzly Bears", p);
        Card chameleon = t.addCard("Clandestine Chameleon", p);
        Card corpse = t.addCardToZone("Grizzly Bears", p, ZoneType.Graveyard);
        Card sheet = Card.fromPaperCard(StaticData.instance().getVariantCards().getCard("Ancestral Hot Dog Minotaur"), p);
        p.getZone(ZoneType.StickerSheets).add(sheet);
        pins.attachToEntity(bear, null);
        for (String stage : java.util.List.of("equipped", "flying", "afflict", "reequipped", "corpse-hidden", "pins-graveyard", "pins-hidden")) {
            switch (stage) {
                case "flying", "afflict" -> {
                    boolean flying = stage.equals("flying");
                    var sticker = StickerSheet.getStickers(sheet).stream()
                        .filter(s -> (flying ? "Flying" : "Afflict:2").equals(s.getKeywords())).findFirst().orElseThrow();
                    (flying ? pins : corpse).addSticker(new forge.game.card.sticker.AppliedSticker(sticker, g.getNextTimestamp()));
                }
                case "reequipped" -> pins.attachToEntity(chameleon, null);
                case "corpse-hidden" -> g.getAction().moveToHand(corpse, null);
                case "pins-graveyard" -> pins = g.getAction().moveToGraveyard(pins, null);
                case "pins-hidden" -> g.getAction().moveToHand(pins, null);
            }
            g.getAction().checkStateEffects(true);
            System.out.printf("TRACE sticker-share-%s|%d/%d|%b|%d|%d/%d|%b|%d|%d%n",
                stage, bear.getNetPower(), bear.getNetToughness(), bear.hasKeyword("Flying"), bear.getStickers().size(),
                chameleon.getNetPower(), chameleon.getNetToughness(), chameleon.hasKeyword("Flying"),
                chameleon.getKeywordMagnitude(forge.game.keyword.Keyword.AFFLICT), chameleon.getStickers().size());
        }
    }

    private static void sharedActivation(CastingTrace t) {
        Game g = t.initAndCreateGame();
        Player p = g.getPlayers().get(1), q = g.getPlayers().get(0);
        Card host = t.addCard("Clandestine Chameleon", p);
        Card donor = t.addCard("Grizzly Bears", p);
        Card sheet = Card.fromPaperCard(StaticData.instance().getVariantCards().getCard("Unhinged Beast Hunt"), p);
        p.getZone(ZoneType.StickerSheets).add(sheet);
        var sticker = StickerSheet.getStickers(sheet).stream().filter(s -> "STK7".equals(s.getSlot())).findFirst().orElseThrow();
        for (String stage : java.util.List.of("before", "sticker", "donor-stolen", "recipient-stolen", "donor-hidden", "recipient-hidden")) {
            switch (stage) {
                case "sticker" -> donor.addSticker(new forge.game.card.sticker.AppliedSticker(sticker, g.getNextTimestamp()));
                case "donor-stolen", "recipient-stolen" -> {
                    Card card = stage.equals("donor-stolen") ? donor : host;
                    card.addTempController(q, g.getNextTimestamp());
                    g.getAction().controllerChangeZoneCorrection(card);
                }
                case "donor-hidden" -> g.getAction().moveToHand(donor, null);
                case "recipient-hidden" -> host = g.getAction().moveToHand(host, null);
            }
            g.getAction().checkStateEffects(true);
            long abilities = host.getSpellAbilities().stream().filter(a -> a.isActivatedAbility() && a.getApi()==forge.game.ability.ApiType.GainLife).count();
            System.out.printf("TRACE sticker-share-activation-%s|%d|%d%n",stage,abilities,host.getStickers().size());
        }
    }

    static void run(CastingTrace t) {
        Game g=t.initAndCreateGame();
        Player p=g.getPlayers().get(1);
        p.setLife(20,null);
        var sheets=new TreeMap<String, Card>();
        for (var pc:StaticData.instance().getVariantCards().getAllCards()) {
            if (pc.getRules().getType().isStickers()) sheets.put(pc.getName(),Card.fromPaperCard(pc,p));
        }
        for (Card sheet:sheets.values()) for(var s:StickerSheet.getStickers(sheet)) {
            System.out.printf("TRACE sticker-sheet-%s|%s|%s|%d|%s|%d%n", sheet.getName(),s.getSlot(),
                s.getKind().name().toLowerCase(java.util.Locale.ROOT),s.getTickets(),s.getDescription(),s.getUniqueVowelCount());
        }
        p.getZone(ZoneType.StickerSheets).add(sheets.get("Eldrazi Guacamole Tightrope"));
        p.setCounters(CounterEnumType.TICKET,2,p,false);
        Card squire=t.addCard("Squire",p);
        t.addCards("Mountain",3,p);
        Card robot=t.addCardToZone("Ticketomaton",p,ZoneType.Hand);
        g.getPhaseHandler().devModeSet(PhaseType.MAIN1,p);t.finishSpyAction(g);
        state("start",g,p,squire);
        var spell=robot.getFirstSpellAbility();spell.setActivatingPlayer(p);
        if (!((PlayerControllerAi)p.getController()).playWithRollback(spell,null)) throw new AssertionError("Ticketomaton could not be cast");
        state("cast",g,p,squire);
        g.getStack().resolveStack();t.finishSpyAction(g);
        state("enters",g,p,squire);
        t.finishStack(g);state("resolved",g,p,squire);
        Card dead=g.getAction().moveToGraveyard(squire,null);t.finishSpyAction(g);state("graveyard",g,p,dead);
        Card inHand=g.getAction().moveToHand(dead,null);t.finishSpyAction(g);state("hand",g,p,inHand);
        attack(t);
        words(t, "_____ Goblin", "Mountain");
        words(t, "_____ Bird Gets the Worm", "Plains");
        words(t, "_____-o-saurus", "Forest");
        words(t, "Wizards of the _____", "Island");
        words(t, "_____ _____ Rocketship", "Mountain");
        words(t, "Wizards of the _____", "Island", PhaseType.MAIN2);
        chooseLetter(t);
        ambassador(t);
        powerDamage(t);
        landStats(t);
        sharedAbilities(t);
        sharedActivation(t);
    }
}
