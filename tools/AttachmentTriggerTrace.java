package forge.ai.simulation;

import forge.ai.ComputerUtil;
import forge.ai.PlayerControllerAi;
import forge.game.Game;
import forge.game.GameActionUtil;
import forge.game.GameEntity;
import forge.game.ability.AbilityKey;
import forge.game.ability.ApiType;
import forge.game.card.Card;
import forge.game.card.CounterEnumType;
import forge.game.combat.Combat;
import forge.game.keyword.Keyword;
import forge.game.phase.PhaseType;
import forge.game.player.DelayedReveal;
import forge.game.player.Player;
import forge.game.player.PlayerActionConfirmMode;
import forge.game.spellability.SpellAbility;
import forge.game.trigger.WrappedAbility;
import forge.game.trigger.TriggerType;
import forge.game.zone.ZoneType;
import forge.util.collect.FCollectionView;
import java.util.ArrayList;
import java.util.List;
import java.util.Map;
import java.util.function.BooleanSupplier;
import java.util.function.Predicate;

public final class AttachmentTriggerTrace extends SimulationTest {
    private static final String FRODO = "Frodo, Determined Hero";

    private Game fixture(String[] own, String[] other) {
        Game game = initAndCreateGame();
        Player p = actor(game), q = opponent(game);
        p.setTeam(1);
        q.setTeam(0);
        for (Player participant : List.of(p, q)) {
            addCards("Plains", 3, participant);
            addCards("Island", 2, participant);
            addCard("Forest", participant);
            addCard("Mountain", participant);
        }
        for (String name : own) addCard(name, p).setSickness(false);
        for (String name : other) addCard(name, q).setSickness(false);
        game.getPhaseHandler().devModeSet(PhaseType.MAIN1, p);
        return game;
    }

    private static Player actor(Game game) { return game.getPlayers().get(1); }
    private static Player opponent(Game game) { return game.getPlayers().get(0); }
    private static Card find(Player p, String name) {
        return p.getCardsIn(ZoneType.Battlefield).stream()
                .filter(c -> c.getName().equals(name)).findFirst().orElseThrow();
    }

    private static void choose(Player p, List<Card> targets, boolean accept, Card attacker) {
        choose(p, targets, () -> accept, item -> true, attacker);
    }

    private static void choose(Player p, List<? extends GameEntity> targets, BooleanSupplier accept,
                               Predicate<Card> move, Card attacker) {
        Game game = p.getGame();
        p.dangerouslySetController(new PlayerControllerAi(game, p, p.getLobbyPlayer()) {
            @Override
            public boolean confirmTrigger(WrappedAbility wrapper) {
                if (wrapper.getWrappedAbility().getApi() == ApiType.Attach) return accept.getAsBoolean();
                return super.confirmTrigger(wrapper);
            }

            @Override
            public boolean confirmAction(SpellAbility sa, PlayerActionConfirmMode mode, String message,
                                         List<String> options, Card item, Map<String, Object> params) {
                if (sa.getApi() == ApiType.Attach) return move.test(item);
                return super.confirmAction(sa, mode, message, options, item, params);
            }

            @Override
            public void declareAttackers(Player who, Combat combat) {
                if (attacker != null) combat.addAttacker(attacker, opponent(game));
            }

            @Override
            public void orderAndPlaySimultaneousSa(List<SpellAbility> abilities) {
                for (SpellAbility ability : abilities) {
                    boolean returnEquipment = ability.getHostCard().getName().equals("Forge Anew")
                            && ability.getApi() == ApiType.ChangeZone;
                    if (!(ability.getApi() == ApiType.Attach || returnEquipment) || !ability.usesTargeting()) {
                        super.orderAndPlaySimultaneousSa(List.of(ability));
                        continue;
                    }
                    ability.resetTargets();
                    for (GameEntity target : targets) {
                        if (!ability.canTarget(target)) throw new AssertionError("Illegal target " + target);
                        ability.getTargets().add(target);
                    }
                    if (!ComputerUtil.playStack(ability, p, game)) {
                        throw new AssertionError("Could not announce " + ability);
                    }
                }
            }
        });
    }

    private static String board(Player player) {
        List<String> rows = new ArrayList<>();
        for (Card c : player.getCardsIn(ZoneType.Battlefield)) {
            if (c.isEquipment() || c.isAura()) {
                GameEntity recipient = c.getEntityAttachedTo();
                String name = "-";
                if (recipient instanceof Card body) name = body.getName();
                else if (recipient instanceof Player p) name = p == actor(p.getGame()) ? "@one" : "@two";
                rows.add(c.getName() + ">" + name);
            } else if (c.isCreature()) {
                rows.add(c.getName() + "=" + c.getNetPower() + "/" + c.getNetToughness() + "/" + c.getDamage());
            }
        }
        rows.sort(String::compareTo);
        return String.join(",", rows);
    }

    private static void trace(Game game, String scenario, String step) {
        System.out.printf("TRACE attachment-trigger|%s|%s|%d|%s|%s%n", scenario, step,
                game.getStack().size(), board(actor(game)), board(opponent(game)));
    }

    private static void finish(Game game) {
        game.getAction().checkStateEffects(true);
        while (game.getStack().addAllTriggeredAbilitiesToStack()) {
            // Targets can create ward triggers during announcement.
        }
    }

    private static void resolve(Game game) {
        game.getStack().resolveStack();
        finish(game);
    }

    private void queueCast(Player p, String name, GameEntity target) {
        var spell = addCardToZone(name, p, ZoneType.Hand).getFirstSpellAbility();
        spell.setActivatingPlayer(p);
        if (!((PlayerControllerAi) p.getController()).playWithRollback(spell,
                sa -> { if (target != null) sa.getTargets().add(target); })) {
            throw new AssertionError("Could not cast " + name);
        }
    }

    private void cast(Player p, String name, GameEntity target) {
        queueCast(p, name, target);
        resolve(p.getGame());
    }

    private void equipmentTokens() {
        for (String scenario : List.of("nettlecyst", "doubled", "choose-second", "panharmonicon",
                "countered", "left", "returned", "phased", "stolen", "rebel")) {
            Game game = switch (scenario) {
                case "nettlecyst" -> fixture(new String[]{"Grizzly Bears", "Ornithopter", "Spear of Heliod"},
                        new String[]{"Ornithopter"});
                case "doubled" -> fixture(new String[]{"Anointed Procession"}, new String[]{});
                case "choose-second" -> fixture(new String[]{"Anointed Procession", "Glorious Anthem"}, new String[]{});
                case "panharmonicon" -> fixture(new String[]{"Panharmonicon"}, new String[]{});
                case "left", "returned", "phased" -> fixture(new String[]{"Glorious Anthem"}, new String[]{});
                case "stolen" -> fixture(new String[]{}, new String[]{"Vedalken Orrery"});
                default -> fixture(new String[]{}, new String[]{});
            };
            Player p = actor(game), q = opponent(game);
            String name = switch (scenario) {
                case "nettlecyst", "stolen" -> "Nettlecyst";
                case "rebel" -> "Barbed Batterfist";
                default -> "Flayer Husk";
            };
            if (scenario.equals("choose-second")) {
                p.dangerouslySetController(new PlayerControllerAi(game, p, p.getLobbyPlayer()) {
                    @Override
                    public <T extends GameEntity> T chooseSingleEntityForEffect(FCollectionView<T> options,
                            DelayedReveal reveal, SpellAbility ability, String title, boolean optional,
                            Player targetedPlayer, Map<String, Object> params) {
                        if (ability.getApi() == ApiType.Attach && ability.getHostCard().getName().equals(name)) {
                            if (options.size() != 2) throw new AssertionError("Expected two new Germs");
                            return options.get(1);
                        }
                        return super.chooseSingleEntityForEffect(options, reveal, ability, title,
                                optional, targetedPlayer, params);
                    }
                });
            }
            cast(p, name, null);
            Card equipment = find(p, name);
            String label = "equipment-token-" + scenario;
            trace(game, label, "announced");
            switch (scenario) {
                case "countered" -> {
                    SpellAbility trigger = game.getStack().peekAbility();
                    SpellAbility stifle = addCardToZone("Stifle", q, ZoneType.Hand).getFirstSpellAbility();
                    stifle.setActivatingPlayer(q);
                    if (!((PlayerControllerAi)q.getController()).playWithRollback(stifle,
                            sa -> sa.getTargets().add(trigger))) {
                        throw new AssertionError("Could not cast Stifle");
                    }
                }
                case "left" -> game.getAction().moveToHand(equipment, null);
                case "returned" -> {
                    Card moved = game.getAction().moveToHand(equipment, null);
                    game.getAction().moveToPlay(moved, p, null, AbilityKey.newMap());
                }
                case "phased" -> equipment.phase(false);
                case "stolen" -> cast(q, "Steal Artifact", equipment);
                default -> { }
            }
            finish(game);
            while (!game.getStack().isEmpty()) {
                resolve(game);
                trace(game, label, "remaining-" + game.getStack().size());
            }
            if (scenario.equals("nettlecyst")) {
                game.getAction().moveToHand(find(p, "Spear of Heliod"), null);
                finish(game);
                trace(game, label, "lost-dual-type");
                equip(p, equipment.getSpellAbilities().stream().filter(SpellAbility::isEquip)
                        .findFirst().orElseThrow(), find(p, "Grizzly Bears"));
                resolve(game);
                trace(game, label, "reequipped");
            }
        }
    }

    private static void jobTrace(Game game, String scenario, String step, Card body) {
        var type = body.getType();
        var subtypes = List.of("Artificer", "Bear", "Blinkmoth", "Hero", "Knight", "Monk", "Warrior")
                .stream().filter(type::hasSubtype).toList();
        System.out.printf("TRACE attachment-trigger|job-%s|%s|%d|%d/%d|%s|%b|%b|%b%n",
                scenario, step, game.getStack().size(), body.getNetPower(), body.getNetToughness(),
                String.join(",", subtypes), body.isColorless(), body.hasKeyword(Keyword.WARD),
                body.hasKeyword(Keyword.FLYING));
    }

    private void jobSubtypes() {
        Game game = fixture(new String[]{"Grizzly Bears"}, new String[]{});
        Player p = actor(game);
        addCards("Plains", 11, p);
        Card bear = find(p, "Grizzly Bears");
        cast(p, "Monk's Fist", null);
        resolve(game);
        Card fist = find(p, "Monk's Fist"), hero = find(p, "Hero Token");
        jobTrace(game, "monk", "created", hero);
        equip(p, attachAbility(p, fist), bear);
        resolve(game);
        jobTrace(game, "monk", "equipped-bear", bear);
        jobTrace(game, "monk", "unequipped-hero", hero);

        queueCast(p, "Clone", null);
        int cloneId = game.getStack().peekAbility().getHostCard().getId();
        resolve(game);
        jobTrace(game, "monk", "clone", game.findById(cloneId));

        fist.phase(false);
        finish(game);
        jobTrace(game, "monk", "phased-out", bear);
        fist.phase(true);
        finish(game);
        jobTrace(game, "monk", "phased-in", bear);

        cast(p, "Warrior's Sword", null);
        resolve(game);
        Card sword = find(p, "Warrior's Sword");
        equip(p, attachAbility(p, sword), bear);
        resolve(game);
        jobTrace(game, "monk", "two-equipment", bear);
        game.getAction().moveToHand(fist, null);
        finish(game);
        jobTrace(game, "monk", "one-equipment", bear);

        game = fixture(new String[]{"Blinkmoth Nexus"}, new String[]{});
        p = actor(game);
        Card nexus = find(p, "Blinkmoth Nexus");
        cast(p, "Monk's Fist", null);
        resolve(game);
        fist = find(p, "Monk's Fist");
        for (String step : List.of("animated", "reanimated")) {
            SpellAbility animation = nexus.getSpellAbilities().stream()
                    .filter(sa -> sa.getApi() == ApiType.Animate).findFirst().orElseThrow();
            animation.setActivatingPlayer(p);
            if (!((PlayerControllerAi) p.getController()).playWithRollback(animation, sa -> {})) {
                throw new AssertionError("Could not animate Blinkmoth Nexus");
            }
            resolve(game);
            jobTrace(game, "timestamp", step, nexus);
            if (step.equals("animated")) {
                equip(p, attachAbility(p, fist), nexus);
                resolve(game);
                jobTrace(game, "timestamp", "equipped", nexus);
            }
        }

        game = fixture(new String[]{"Grizzly Bears"}, new String[]{});
        p = actor(game);
        bear = find(p, "Grizzly Bears");
        cast(p, "Paladin's Arms", null);
        resolve(game);
        hero = find(p, "Hero Token");
        jobTrace(game, "paladin", "created", hero);
        equip(p, attachAbility(p, find(p, "Paladin's Arms")), bear);
        resolve(game);
        jobTrace(game, "paladin", "equipped-bear", bear);
        jobTrace(game, "paladin", "unequipped-hero", hero);

        game = fixture(new String[]{"Ornithopter"}, new String[]{"Sol Ring"});
        p = actor(game);
        cast(p, "Machinist's Arsenal", null);
        resolve(game);
        hero = find(p, "Hero Token");
        jobTrace(game, "machinist", "created", hero);
        game.getAction().moveToHand(find(p, "Ornithopter"), null);
        finish(game);
        jobTrace(game, "machinist", "lost-artifact", hero);

        game = fixture(new String[]{}, new String[]{});
        p = actor(game);
        cast(p, "Dragoon's Lance", null);
        resolve(game);
        hero = find(p, "Hero Token");
        jobTrace(game, "dragoon", "own-turn", hero);
        game.getPhaseHandler().devModeSet(PhaseType.MAIN1, opponent(game));
        finish(game);
        jobTrace(game, "dragoon", "opponent-turn", hero);
    }

    private void frodo() {
        for (String name : List.of("attached", "declined", "equipment-returned", "recipient-left")) {
            Game game = fixture(new String[]{"Vulshok Morningstar", "Bonesplitter", "Loxodon Warhammer",
                    "Grizzly Bears"}, new String[]{"Vulshok Morningstar"});
            Player p = actor(game);
            Card target = find(p, "Vulshok Morningstar");
            choose(p, List.of(target), !name.equals("declined"), null);
            cast(p, FRODO, null);
            trace(game, name, "announced");
            if (name.equals("equipment-returned")) {
                Card moved = game.getAction().moveToHand(target, null);
                game.getAction().moveToPlay(moved, p, null, AbilityKey.newMap());
            } else if (name.equals("recipient-left")) {
                game.getAction().moveToHand(find(p, FRODO), null);
            }
            resolve(game);
            trace(game, name, "resolved");
        }
    }

    private void attack() {
        Game game = fixture(new String[]{FRODO, "Loxodon Warhammer"}, new String[]{});
        Player p = actor(game);
        Card frodo = find(p, FRODO);
        choose(p, List.of(find(p, "Loxodon Warhammer")), true, frodo);
        var phases = game.getPhaseHandler();
        phases.devModeSet(PhaseType.COMBAT_DECLARE_ATTACKERS, p);
        phases.setCombat(new Combat(p));
        phases.devDeclareAttackers();
        finish(game);
        trace(game, "attack", "announced");
        resolve(game);
        cast(opponent(game), "Lightning Bolt", frodo);
        trace(game, "attack", "damage-on-its-turn");
    }

    private void armory() {
        for (String name : List.of("armory-all", "armory-partial", "armory-zero")) {
            Game game = fixture(new String[]{"Vulshok Morningstar", "Grizzly Bears"},
                    new String[]{"Loxodon Warhammer", "Silvercoat Lion"});
            Player p = actor(game), q = opponent(game);
            Card own = find(p, "Vulshok Morningstar"), other = find(q, "Loxodon Warhammer");
            own.attachToEntity(find(p, "Grizzly Bears"), null, false);
            other.attachToEntity(find(q, "Silvercoat Lion"), null, false);
            choose(p, name.equals("armory-zero") ? List.of() : List.of(own, other), true, null);
            cast(p, "Armory Automaton", null);
            trace(game, name, "announced");
            if (name.equals("armory-partial")) game.getAction().moveToHand(other, null);
            resolve(game);
            trace(game, name, "resolved");
        }
    }

    private void entrants() {
        Game game = fixture(new String[]{"Grizzly Bears"}, new String[]{"Silvercoat Lion"});
        Player p = actor(game);
        choose(p, List.of(find(p, "Grizzly Bears")), true, null);
        cast(p, "Bramble Armor", null);
        trace(game, "armor", "announced");
        resolve(game);
        trace(game, "armor", "resolved");

        game = fixture(new String[]{"Sigarda's Aid", "Grizzly Bears", "Bonesplitter"}, new String[]{});
        p = actor(game);
        game.getPhaseHandler().devModeSet(PhaseType.MAIN1, opponent(game));
        choose(p, List.of(find(p, "Grizzly Bears")), true, null);
        cast(p, "Vulshok Morningstar", null);
        trace(game, "aid", "announced");
        resolve(game);
        trace(game, "aid", "resolved");
    }

    private static void traceBonus(Game game, String mode, String step, Card bear) {
        System.out.printf("TRACE attachment-trigger|%s|%s|%d|%b|%b%n", mode, step,
                game.getStack().size(), bear.hasKeyword(Keyword.HEXPROOF), bear.hasKeyword(Keyword.INDESTRUCTIBLE));
    }

    private void bonuses() {
        for (String mode : List.of("armor-held", "armor-gone")) {
            Game game = fixture(new String[]{"Grizzly Bears"}, new String[]{});
            Player p = actor(game);
            Card bear = find(p, "Grizzly Bears");
            choose(p, List.of(bear), true, null);
            cast(p, "Celestial Armor", null);
            if (mode.equals("armor-gone")) game.getAction().moveToHand(find(p, "Celestial Armor"), null);
            resolve(game);
            traceBonus(game, mode, "follow-up", bear);
            var phases = game.getPhaseHandler();
            phases.devModeSet(PhaseType.END_OF_TURN, p);
            if (!phases.devAdvanceThroughTurnEnd(PhaseType.UPKEEP, () -> {
                while (!game.getStack().isEmpty()) resolve(game);
            })) throw new AssertionError("Could not run cleanup");
            traceBonus(game, mode, "cleanup", bear);
        }
        Game game = fixture(new String[]{"Prodigal Sorcerer", "Swamp"}, new String[]{"Silvercoat Lion"});
        Player p = actor(game);
        Card pinger = find(p, "Prodigal Sorcerer"), lion = find(opponent(game), "Silvercoat Lion");
        choose(p, List.of(pinger), true, null);
        cast(p, "Barbed Bloodletter", null);
        resolve(game);
        var ping = pinger.getSpellAbilities().stream().filter(SpellAbility::isActivatedAbility).findFirst().orElseThrow();
        ping.setActivatingPlayer(p);
        if (!((PlayerControllerAi) p.getController()).playWithRollback(ping, sa -> sa.getTargets().add(lion))) {
            throw new AssertionError("Could not activate Sorcerer");
        }
        resolve(game);
        System.out.printf("TRACE attachment-trigger|bloodletter|damage|%d|%d%n",
                lion.getCounters(CounterEnumType.M1M1), lion.getDamage());
    }

    private void blade() {
        for (String outcome : List.of("accepted", "declined", "returned")) {
            Game game = fixture(new String[]{"Hero's Blade"}, new String[]{});
            Player p = actor(game);
            choose(p, List.of(), true, null);
            cast(p, "Grizzly Bears", null);
            if (outcome.equals("accepted")) trace(game, "blade", "nonlegendary");
            cast(p, "Isamaru, Hound of Konda", null);
            if (outcome.equals("accepted")) trace(game, "blade", "announced");
            if (outcome.equals("returned")) {
                Card dog = game.getAction().moveToHand(find(p, "Isamaru, Hound of Konda"), null);
                game.getAction().moveToPlay(dog, p, null, AbilityKey.newMap());
                finish(game);
                if (game.getStack().size() != 2) throw new AssertionError("Expected both Blade triggers");
                choose(p, List.of(), false, null);
                resolve(game);
            }
            choose(p, List.of(), !outcome.equals("declined"), null);
            resolve(game);
            trace(game, "blade", outcome);
        }
    }

    private void battlemaster() {
        Game game = fixture(new String[]{"Bonesplitter", "Mountain"}, new String[]{"Vulshok Morningstar"});
        Player p = actor(game);
        cast(p, "Vulshok Battlemaster", null);
        trace(game, "battlemaster", "announced");
        game.getAction().moveToHand(find(p, "Bonesplitter"), null);
        addCard("Loxodon Warhammer", p);
        resolve(game);
        trace(game, "battlemaster", "resolved");
    }

    private static void beginCombat(Game game) {
        Player p = actor(game);
        game.getPhaseHandler().devModeSet(PhaseType.COMBAT_BEGIN, p);
        game.getAction().checkStateEffects(true);
        game.getTriggerHandler().runTrigger(TriggerType.Phase, AbilityKey.mapFromPlayer(p), false);
        finish(game);
    }

    private void ardenn() {
        Game game = fixture(new String[]{"Ardenn, Intrepid Archaeologist", "Bonesplitter", "Loxodon Warhammer",
                "Grizzly Bears", "Silvercoat Lion"}, new String[]{"Vulshok Morningstar", "Deadly Insect"});
        Player p = actor(game);
        cast(p, "Shielded by Faith", find(p, "Silvercoat Lion"));
        choose(p, List.of(find(p, "Grizzly Bears")), () -> true,
                item -> !item.getName().equals("Bonesplitter"), null);
        beginCombat(game);
        trace(game, "ardenn", "announced");
        resolve(game);
        trace(game, "ardenn", "resolved");

        for (boolean returned : List.of(false, true)) {
            game = fixture(new String[]{"Ardenn, Intrepid Archaeologist", "Grizzly Bears", "Bonesplitter",
                    "Swamp", "Swamp"}, new String[]{});
            p = actor(game);
            cast(p, "Cruel Reality", p);
            Card bear = find(p, "Grizzly Bears");
            choose(p, List.of(returned ? bear : opponent(game)), () -> true, item -> true, null);
            beginCombat(game);
            if (returned) {
                Card moved = game.getAction().moveToHand(bear, null);
                game.getAction().moveToPlay(moved, p, null, AbilityKey.newMap());
                finish(game);
            } else {
                trace(game, "ardenn-player", "announced");
            }
            resolve(game);
            trace(game, returned ? "ardenn-return" : "ardenn-player", "resolved");
        }
    }

    private void dredgingClaw() {
        Game game = fixture(new String[]{"Dredging Claw"}, new String[]{"Swamp"});
        Player p = actor(game), q = opponent(game);
        choose(p, List.of(), true, null);
        cast(p, "Grizzly Bears", null);
        trace(game, "dredging-claw", "cast-from-hand");
        Card buried = game.getAction().moveToGraveyard(find(p, "Grizzly Bears"), null);
        game.getPhaseHandler().devModeSet(PhaseType.MAIN1, q);
        cast(q, "Reanimate", buried);
        trace(game, "dredging-claw", "announced");
        resolve(game);
        trace(game, "dredging-claw", "resolved");
    }

    private static SpellAbility attachAbility(Player p, Card equipment) {
        SpellAbility ability = equipment.getSpellAbilities().stream()
                .filter(sa -> sa.isActivatedAbility() && sa.getApi() == ApiType.Attach)
                .findFirst().orElseThrow();
        ability.setActivatingPlayer(p);
        return ability;
    }

    private static void equip(Player p, SpellAbility ability, Card target) {
        if (!ability.canPlay() || !ability.canTarget(target)
                || !((PlayerControllerAi) p.getController()).playWithRollback(ability, sa -> sa.getTargets().add(target))) {
            throw new AssertionError("Could not activate " + ability + " targeting " + target);
        }
    }

    private void shikari() {
        Game game = fixture(new String[]{"Leonin Shikari", "Grizzly Bears", "Vulshok Morningstar",
                "Darksteel Garrison"}, new String[]{});
        Player p = actor(game), q = opponent(game);
        game.getPhaseHandler().devModeSet(PhaseType.MAIN1, q);
        var spell = addCardToZone("Bonesplitter", p, ZoneType.Hand).getFirstSpellAbility();
        spell.setActivatingPlayer(p);
        if (spell.canPlay() || attachAbility(p, find(p, "Darksteel Garrison")).canPlay()) {
            throw new AssertionError("Equip permission applied to a spell or Fortify");
        }
        Card bear = find(p, "Grizzly Bears");
        queueCast(q, "Lightning Bolt", bear);
        var ability = attachAbility(p, find(p, "Vulshok Morningstar"));
        equip(p, ability, bear);
        trace(game, "shikari", "responded");
        game.getAction().moveToHand(find(p, "Leonin Shikari"), null);
        resolve(game);
        resolve(game);
        trace(game, "shikari", "resolved");
    }

    private static List<SpellAbility> freeEquip(Player p, SpellAbility ability) {
        return GameActionUtil.getAlternativeCosts(ability, p, false).stream()
                .filter(sa -> sa.getPayCosts().getTotalMana().isZero()).toList();
    }

    private void forgeAnew() {
        Game game = fixture(new String[]{"Grizzly Bears", "Vulshok Morningstar"}, new String[]{});
        Player p = actor(game), q = opponent(game);
        Card buried = addCardToZone("Bonesplitter", p, ZoneType.Graveyard);
        addCardToZone("Loxodon Warhammer", p, ZoneType.Graveyard);
        choose(p, List.of(buried), true, null);
        cast(p, "Forge Anew", null);
        resolve(game);
        trace(game, "forge-anew", "recovered");
        beginCombat(game);
        Card bear = find(p, "Grizzly Bears");
        var recovered = attachAbility(p, find(p, "Bonesplitter"));
        var next = attachAbility(p, find(p, "Vulshok Morningstar"));
        equip(p, freeEquip(p, recovered).getFirst(), bear);
        if (!freeEquip(p, next).isEmpty()) throw new AssertionError("Offered a second free equip");
        resolve(game);
        trace(game, "forge-anew", "first-free");
        equip(p, next, bear);
        resolve(game);
        trace(game, "forge-anew", "second-paid");

        game.getPhaseHandler().devModeSet(PhaseType.UPKEEP, q);
        game.getStack().onNextTurn();
        recovered = attachAbility(p, find(p, "Bonesplitter"));
        if (recovered.canPlay() || !freeEquip(p, recovered).isEmpty()) {
            throw new AssertionError("Forge Anew permission applied in an opponent's turn");
        }
        game.getPhaseHandler().devModeSet(PhaseType.UPKEEP, p);
        game.getStack().onNextTurn();
        equip(p, freeEquip(p, recovered).getFirst(), bear);
        resolve(game);
        trace(game, "forge-anew", "next-own-turn");
    }

    public static void main(String[] args) {
        try {
            var trace = new AttachmentTriggerTrace();
            trace.initializeModel();
            trace.frodo();
            trace.attack();
            trace.armory();
            trace.entrants();
            trace.bonuses();
            trace.blade();
            trace.battlemaster();
            trace.ardenn();
            trace.dredgingClaw();
            trace.shikari();
            trace.forgeAnew();
            trace.equipmentTokens();
            trace.jobSubtypes();
        } catch (Throwable error) {
            error.printStackTrace();
            System.exit(1);
        }
        System.exit(0);
    }
}
