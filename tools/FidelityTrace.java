package forge.ai;

import forge.ai.simulation.GameSimulator;
import forge.game.Game;
import forge.game.card.Card;
import forge.game.card.CardCollection;
import forge.game.card.CounterEnumType;
import forge.game.phase.PhaseType;
import forge.game.player.Player;
import forge.game.spellability.SpellAbility;
import forge.game.zone.ZoneType;
import java.util.ArrayList;
import java.util.List;

final class FidelityTrace {
  private static void trace(String mode, String step, Game g, Player p, Player q) {
    var values = new ArrayList<String>();
    values.add(Integer.toString(g.getStack().size()));
    for (Player s : List.of(p, q)) {
      values.add(ActivationTrace.board(s));
      for (ZoneType z : List.of(ZoneType.Hand, ZoneType.Library, ZoneType.Graveyard)) {
        var names = s.getCardsIn(z).stream().map(Card::getName);
        values.add(String.join(",", (z == ZoneType.Library ? names : names.sorted()).toList()));
      }
    }
    var departed = new ArrayList<String>();
    for (Card c : g.getLeftBattlefieldThisTurn()) {
      String counters =
          c.isPlaneswalker()
              ? "L" + c.getCounters(CounterEnumType.LOYALTY)
              : c.getNetPower() + "/" + c.getNetToughness();
      departed.add(
          c.getName()
              + "/"
              + (c.getController().equals(p) ? 1 : 2)
              + "/"
              + c.isTapped()
              + "/"
              + counters);
    }
    values.add(String.join(",", departed));
    System.out.println("TRACE fidelity-" + mode + "-" + step + "|" + String.join("|", values));
  }

  static void run(CastingTrace t) {
    hydraDamage(t);
    sagas(t);
    werewolves(t);
    temporaryCopies(t);
    sarkhan(t);
    for (String mode :
        List.of(
            "each",
            "self",
            "opponent",
            "stifle",
            "mill",
            "mill-self",
            "history",
            "returned",
            "token-history")) {
      Game g = t.initAndCreateGame();
      Player p = g.getPlayers().get(1), q = g.getPlayers().get(0);
      p.setTeam(1);
      q.setTeam(0);
      p.setLife(20, null);
      q.setLife(20, null);
      g.getPhaseHandler().devModeSet(PhaseType.MAIN1, p);
      if (List.of("history", "returned", "token-history").contains(mode)) {
        Card bear;
        if (mode.equals("token-history")) {
          t.addCards("Plains", 2, q);
          t.addCard("Forest", q);
          if (!t.cast(t.addCardToZone("Raise the Alarm", q, ZoneType.Hand), q, null))
            throw new AssertionError("Raise the Alarm");
          t.finishStack(g);
          bear =
              q.getCardsIn(ZoneType.Battlefield).stream()
                  .filter(Card::isToken)
                  .findFirst()
                  .orElseThrow();
          if (!t.cast(
              t.addCardToZone("Giant Growth", q, ZoneType.Hand),
              q,
              sa -> sa.getTargets().add(bear))) throw new AssertionError("Giant Growth");
          t.finishStack(g);
        } else {
          bear = t.addCard("Grizzly Bears", q);
          bear.addCounterInternal(CounterEnumType.P1P1, 2, q, false, null, null);
          bear.setTapped(true);
        }
        t.finishSpyAction(g);
        if (mode.equals("returned")) {
          Card hand = g.getAction().moveToHand(bear, null);
          g.getAction().moveToPlay(hand, null, null);
        } else {
          g.getAction().destroy(bear, null, false, null);
        }
        t.finishSpyAction(g);
        trace(mode, "live", g, p, q);
        Game copy = new GameSimulator(g, p).getSimulatedGameState();
        trace(mode, "copy", copy, copy.getPlayer(p.getId()), copy.getPlayer(q.getId()));
        continue;
      }
      boolean mill = mode.startsWith("mill");
      Card jace = t.addCard("Jace Beleren", p);
      jace.addCounterInternal(CounterEnumType.LOYALTY, mill ? 10 : 3, p, false, null, null);
      for (Player s : List.of(p, q)) {
        for (String name : List.of("Island", "Narcomoeba", "Forest"))
          t.addCardToZone(name, s, ZoneType.Library);
        if (mill) {
          for (int i = 0; i < 17; i++) t.addCardToZone("Plains", s, ZoneType.Library);
          t.addCardToZone("Mountain", s, ZoneType.Library);
        }
      }
      if (mode.equals("stifle")) t.addCard("Island", q);
      t.finishSpyAction(g);
      int index = mill ? 2 : mode.equals("each") || mode.equals("stifle") ? 0 : 1;
      SpellAbility ability =
          jace.getSpellAbilities().stream()
              .filter(SpellAbility::isPwAbility)
              .skip(index)
              .findFirst()
              .orElseThrow()
              .copy();
      ability.setActivatingPlayer(p);
      Player target = mode.equals("self") || mode.equals("mill-self") ? p : q;
      if (!((PlayerControllerAi) p.getController())
          .playWithRollback(
              ability,
              sa -> {
                if (sa.usesTargeting()) sa.getTargets().add(target);
              })) throw new AssertionError(mode);
      t.finishSpyAction(g);
      trace(mode, "activated", g, p, q);
      if (mode.equals("stifle")) DarettiTrace.stifle(t, g, q);
      g.getStack().resolveStack();
      t.finishSpyAction(g);
      trace(mode, "first", g, p, q);
      t.finishStack(g);
      trace(mode, "done", g, p, q);
    }
    danger(t);
  }

  private static void hydraDamage(CastingTrace t) {
    for (boolean leyline : List.of(false, true)) {
      Game g = t.initAndCreateGame();
      Player p = g.getPlayers().get(1);
      p.setTeam(1);
      g.getPlayers().get(0).setTeam(0);
      g.getPhaseHandler().devModeSet(PhaseType.MAIN1, p);
      Card polukranos = t.addCard("Polukranos, Unchained", p);
      polukranos.addCounterInternal(CounterEnumType.P1P1, 6, p, false, null, null);
      t.addCard("Phyrexian Hydra", p);
      if (leyline) t.addCard("Leyline of Punishment", p);
      t.addCards("Mountain", 4, p);
      t.finishSpyAction(g);
      for (int i = 0; i <= 2; i++) {
        if (i > 0) {
          if (!t.cast(t.addCardToZone("Pyroclasm", p, ZoneType.Hand), p, null))
            throw new AssertionError("Pyroclasm");
          t.finishStack(g);
        }
        var stats = new ArrayList<String>();
        for (String name : List.of("Polukranos, Unchained", "Phyrexian Hydra")) {
          Card c = p.getCardsIn(ZoneType.Battlefield).stream()
              .filter(b -> b.getName().equals(name)).findFirst().orElse(null);
          stats.add(c == null ? "gone" : c.getCounters(CounterEnumType.P1P1) + "/"
              + c.getCounters(CounterEnumType.M1M1) + "/" + c.getDamage() + "/"
              + c.getNetPower() + "/" + c.getNetToughness());
        }
        System.out.println("TRACE prevention-hydras-" + leyline + "-" + i + "|"
            + String.join("|", stats) + "|" + p.getCardsIn(ZoneType.Graveyard).size());
      }
    }
  }

  private static void sagaState(String mode, String step, Game game, Player p) {
    var objects = new ArrayList<String>();
    for (Card c : p.getCardsIn(ZoneType.Battlefield)) {
      if (c.isLand()) continue;
      objects.add(c.getName() + "/" + c.getCounters(CounterEnumType.LORE) + "/" + c.getCMC()
          + "/" + c.isToken() + "/" + c.isTransformed() + "/" + c.isTransformable()
          + (c.isCreature() ? "/" + c.getNetPower() + "/" + c.getNetToughness()
              + "/" + c.hasKeyword(forge.game.keyword.Keyword.HASTE) : ""));
    }
    objects.sort(String::compareTo);
    String grave = String.join(",", p.getCardsIn(ZoneType.Graveyard).stream().map(Card::getName).sorted().toList());
    System.out.println("TRACE saga-" + mode + "-" + step + "|" + game.getStack().size()
        + "|" + String.join(",", objects) + "|" + grave);
  }

  private static void sagas(CastingTrace t) {
    for (String mode : List.of("normal", "stifle", "double", "benalia")) {
      Game g = t.initAndCreateGame();
      Player p = g.getPlayers().get(1), q = g.getPlayers().get(0);
      p.setTeam(1);
      q.setTeam(0);
      g.getPhaseHandler().devModeSet(PhaseType.MAIN1, p);
      t.addCards(mode.equals("benalia") ? "Plains" : "Mountain", 3, p);
      t.addCard("Island", q);
      if (mode.equals("double")) t.addCard("Doubling Season", p);
      String name = mode.equals("benalia") ? "History of Benalia" : "Fable of the Mirror-Breaker";
      if (!t.cast(t.addCardToZone(name, p, ZoneType.Hand), p, null)) throw new AssertionError(name);
      g.getStack().resolveStack();
      t.finishSpyAction(g);
      sagaState(mode, "entry", g, p);
      t.finishStack(g);
      sagaState(mode, "settled", g, p);
      for (int chapter = mode.equals("double") ? 3 : 2; chapter <= 3; chapter++) {
        g.getPhaseHandler().devModeSet(PhaseType.DRAW, p, chapter);
        if (!g.getPhaseHandler().devAdvanceToPhase(PhaseType.MAIN1)) throw new AssertionError("precombat main");
        t.finishSpyAction(g);
        sagaState(mode, "chapter" + chapter, g, p);
        if (chapter == 3 && mode.equals("stifle")) {
          var trigger = g.getStack().peekAbility();
          if (!t.cast(t.addCardToZone("Stifle", q, ZoneType.Hand), q, sa -> sa.getTargets().add(trigger)))
            throw new AssertionError("counter chapter");
        }
        t.finishStack(g);
        sagaState(mode, "after" + chapter, g, p);
      }
    }
    for (String mode : List.of("copy", "copy-stifle", "display-only")) {
      Game g = t.initAndCreateGame();
      Player p = g.getPlayers().get(1), q = g.getPlayers().get(0);
      p.setTeam(1);
      q.setTeam(0);
      g.getPhaseHandler().devModeSet(PhaseType.MAIN2, p);
      Card kiki = t.addCard("Kiki-Jiki, Mirror Breaker", p);
      Card gargoyle = t.addCard("Thraben Gargoyle", p);
      t.addCards("Mountain", 6, p);
      t.addCard("Parallel Lives", p);
      t.addCard("Island", q);
      t.finishSpyAction(g);
      if (mode.equals("display-only")) {
        gargoyle.setState(forge.card.CardStateName.Backside, true);
      } else {
        var transform = gargoyle.getSpellAbilities().stream()
            .filter(a -> a.getApi() == forge.game.ability.ApiType.SetState).findFirst().orElseThrow().copy();
        transform.setActivatingPlayer(p);
        if (!((PlayerControllerAi) p.getController()).playWithRollback(transform, null))
          throw new AssertionError("Gargoyle transform");
        t.finishStack(g);
      }
      var sa = kiki.getSpellAbilities().stream()
          .filter(a -> a.getApi() == forge.game.ability.ApiType.CopyPermanent).findFirst().orElseThrow().copy();
      sa.setActivatingPlayer(p);
      if (!((PlayerControllerAi) p.getController()).playWithRollback(sa, a -> a.getTargets().add(gargoyle)))
        throw new AssertionError(mode);
      t.finishStack(g);
      sagaState(mode, "created", g, p);
      Game copy = new GameSimulator(g, p).getSimulatedGameState();
      Player copiedPlayer = copy.getPlayers().stream().filter(s -> s.getId() == p.getId()).findFirst().orElseThrow();
      sagaState(mode, "simulation", copy, copiedPlayer);
      if (!g.getPhaseHandler().devAdvanceToPhase(PhaseType.END_OF_TURN)) throw new AssertionError("end step");
      t.finishSpyAction(g);
      sagaState(mode, "end", g, p);
      if (mode.equals("copy-stifle")) DarettiTrace.stifle(t, g, q);
      t.finishStack(g);
      sagaState(mode, "finished", g, p);
    }
  }

  private static void temporaryCopies(CastingTrace t) {
    for (boolean land : List.of(false, true)) {
      Game g = t.initAndCreateGame();
      Player p = g.getPlayers().get(1), q = g.getPlayers().get(0);
      p.setTeam(1);
      q.setTeam(0);
      p.setLife(20, null);
      q.setLife(20, null);
      g.getPhaseHandler().devModeSet(PhaseType.MAIN1, p);
      t.addCards("Forest", land ? 7 : 4, p);
      t.addCards("Island", land ? 7 : 1, p);
      Card host = t.addCard(land ? "Wastes" : "Kruin Outlaw", land ? p : q);
      t.addCard(land ? "Raging Goblin" : "Elite Vanguard", p);
      var first = t.addCardToZone(land ? "Awakening of Vitu-Ghazi" : "Cytoshape", p, ZoneType.Hand).getFirstSpellAbility();
      var second = t.addCardToZone(land ? "Cytoshape" : "Moonmist", p, ZoneType.Hand).getFirstSpellAbility();
      first.setActivatingPlayer(p);
      second.setActivatingPlayer(p);
      first.getTargets().add(host);
      if (land) second.getTargets().add(host);
      GameSimulator sim = new GameSimulator(g, p);
      for (String step : List.of("start", "first", "second", "cleanup")) {
        if (step.equals("first")) sim.simulateSpellAbility(first);
        if (step.equals("second")) sim.simulateSpellAbility(second);
        if (step.equals("cleanup")) sim.getSimulatedGameState().getPhaseHandler().devAdvanceToPhase(PhaseType.CLEANUP);
        Card c = sim.getSimulatedGameState().findById(host.getId());
        System.out.printf("TRACE temporary-copy-%s-%s|%s|%s|%s|%s|%s|%s|%s|%s|%s|%d%n",
            land ? "land" : "werewolf", step, c.getName(), c.isCloned(), c.canTransform(null),
            c.isBackSide(), c.isLand(), c.getType().isLegendary(), c.getType().hasSubtype("Goblin"),
            c.hasKeyword(forge.game.keyword.Keyword.HASTE), c.getNetPower() + "/" + c.getNetToughness(),
            c.getCounters(CounterEnumType.P1P1));
        Game simGame = sim.getSimulatedGameState();
        Game copied = new GameSimulator(simGame, simGame.getPlayer(p.getId())).getSimulatedGameState();
        Card found = copied.findById(host.getId());
        System.out.printf("TRACE temporary-copy-snapshot-%s-%s|%s|%s|%s|%s|%s|%d%n",
            land ? "land" : "werewolf", step, found.getName(), found.isCloned(), found.canTransform(null),
            found.isBackSide(), found.getType().hasSubtype("Goblin"), found.getCounters(CounterEnumType.P1P1));
      }
    }
  }

  private static void sarkhan(CastingTrace t) {
    for (boolean emblem : List.of(false, true)) {
      Game g = t.initAndCreateGame();
      Player p = g.getPlayers().get(1), q = g.getPlayers().get(0);
      p.setTeam(1);
      q.setTeam(0);
      p.setLife(20, null);
      q.setLife(20, null);
      g.getPhaseHandler().devModeSet(PhaseType.MAIN2, p, 3);
      Card walker = t.addCard("Sarkhan, the Dragonspeaker", p);
      walker.addCounterInternal(CounterEnumType.LOYALTY, emblem ? 6 : 4, p, false, null, null);
      t.addCardToZone("Mountain", p, ZoneType.Hand);
      for (int i = 0; i < 6; i++) t.addCardToZone("Mountain", p, ZoneType.Library);
      var sa = walker.getSpellAbilities().stream().filter(SpellAbility::isPwAbility)
          .skip(emblem ? 2 : 0).findFirst().orElseThrow().copy();
      sa.setActivatingPlayer(p);
      if (!((PlayerControllerAi) p.getController()).playWithRollback(sa, null)) throw new AssertionError("Sarkhan");
      t.finishStack(g);
      for (String step : List.of("resolved", "end", "after-end", "cleanup", "next-draw", "after-draw")) {
        switch (step) {
          case "end" -> { g.getPhaseHandler().devAdvanceToPhase(PhaseType.END_OF_TURN); t.finishSpyAction(g); }
          case "after-end", "after-draw" -> t.finishStack(g);
          case "cleanup" -> g.getPhaseHandler().devAdvanceToPhase(PhaseType.CLEANUP);
          case "next-draw" -> {
            g.getPhaseHandler().devModeSet(PhaseType.UPKEEP, p, 5);
            g.getPhaseHandler().devAdvanceToPhase(PhaseType.DRAW);
            t.finishSpyAction(g);
          }
        }
        boolean present = walker.isInZone(ZoneType.Battlefield);
        System.out.printf("TRACE sarkhan-%s-%s|%s|%s|%s|%d|%d|%d%n", emblem ? "emblem" : "dragon",
            step, present, present && walker.isCreature(), present && walker.isPlaneswalker(),
            g.getStack().size(), p.getCardsIn(ZoneType.Hand).size(), p.getCardsIn(ZoneType.Library).size());
      }
    }
  }

  private static void werewolves(CastingTrace t) {
    Game g = t.initAndCreateGame();
    Player p = g.getPlayers().get(1), q = g.getPlayers().get(0);
    p.setTeam(1);
    q.setTeam(0);
    p.setLife(20, null);
    q.setLife(20, null);
    g.getPhaseHandler().devModeSet(PhaseType.MAIN1, p);
    t.addCard("Reckless Waif", p);
    t.addCard("Kruin Outlaw", p);
    t.addCards("Mountain", 2, p);
    t.addCards("Mountain", 2, q);
    t.finishSpyAction(g);
    for (String casts : List.of("none", "one-each", "two-by-one")) {
      Player active = g.getPhaseHandler().getPlayerTurn();
      g.getPhaseHandler().devModeSet(PhaseType.MAIN1, active);
      if (!casts.equals("none")) {
        for (Player caster : List.of(p, casts.equals("one-each") ? q : p)) {
          Player target = caster == p ? q : p;
          if (!t.cast(t.addCardToZone("Shock", caster, ZoneType.Hand), caster, a -> a.getTargets().add(target)))
            throw new AssertionError(casts);
          t.finishStack(g);
        }
      }
      g.getPhaseHandler().devModeSet(PhaseType.END_OF_TURN, active);
      if (!g.getPhaseHandler().devAdvanceThroughTurnEnd(PhaseType.UPKEEP, () -> t.finishStack(g)))
        throw new AssertionError(casts);
      t.finishSpyAction(g);
      sagaState("werewolves", casts + "-upkeep", g, p);
      t.finishStack(g);
      sagaState("werewolves", casts + "-resolved", g, p);
    }
  }

  private static void danger(CastingTrace t) {
    Game g = t.initAndCreateGame();
    Player p = g.getPlayers().get(1), q = g.getPlayers().get(0);
    p.setTeam(1);
    q.setTeam(0);
    p.setLife(20, null);
    q.setLife(20, null);
    for (String stage : List.of("empty", "bears", "angels", "elementals")) {
      int[] lives;
      switch (stage) {
        case "bears" -> {
          t.addCards("Grizzly Bears", 2, q);
          lives = new int[] {20, 12, 8, 5, 4, 3, 2, 1};
        }
        case "angels" -> {
          t.addCards("Serra Angel", 2, q);
          t.addCard("Grizzly Bears", p);
          lives = new int[] {20, 14, 10, 7, 5, 3};
        }
        case "elementals" -> {
          t.addCards("Air Elemental", 3, q);
          lives = new int[] {20, 9, 6};
        }
        default -> lives = new int[] {20};
      }
      for (int life : lives) {
        p.setLife(life, null);
        int serious = ComputerUtil.predictNextCombatsRemainingLife(p, true, true, 0, null);
        int ordinary = ComputerUtil.predictNextCombatsRemainingLife(p, false, true, 0, null);
        int level = ComputerUtil.predictNextCombatsDanger(p, p.getOpponents());
        System.out.println(
            "TRACE fidelity-danger-"
                + stage
                + "-"
                + life
                + "|"
                + serious
                + "|"
                + ordinary
                + "|"
                + level);
      }
    }
    g = t.initAndCreateGame();
    p = g.getPlayers().get(1);
    q = g.getPlayers().get(0);
    p.setTeam(1);
    q.setTeam(0);
    p.setLife(3, null);
    q.setLife(20, null);
    t.addCard("Grizzly Bears", q);
    Card wall = t.addCard("Wall of Stone", p);
    for (boolean exclude : List.of(false, true)) {
      CardCollection omitted = new CardCollection();
      if (exclude) omitted.add(wall);
      for (int payment : List.of(0, 1, 3)) {
        int serious = ComputerUtil.predictNextCombatsRemainingLife(p, true, true, payment, omitted);
        int ordinary =
            ComputerUtil.predictNextCombatsRemainingLife(p, false, true, payment, omitted);
        System.out.println(
            "TRACE fidelity-payment-" + exclude + "-" + payment + "|" + serious + "|" + ordinary);
      }
    }
    g = t.initAndCreateGame();
    p = g.getPlayers().get(1);
    q = g.getPlayers().get(0);
    p.setTeam(1);
    q.setTeam(0);
    p.setLife(20, null);
    q.setLife(20, null);
    t.addCard("Glistener Elf", q);
    for (int poison : List.of(6, 7, 8, 9)) {
      p.setPoisonCounters(poison, q);
      System.out.println(
          "TRACE fidelity-infect-"
              + poison
              + "|"
              + ComputerUtil.predictNextCombatsDanger(p, p.getOpponents()));
    }
    for (String mode : List.of("furnace", "exalted")) {
      g = t.initAndCreateGame();
      p = g.getPlayers().get(1);
      q = g.getPlayers().get(0);
      p.setTeam(1);
      q.setTeam(0);
      p.setLife(mode.equals("furnace") ? 8 : 5, null);
      q.setLife(20, null);
      t.addCard(mode.equals("furnace") ? "Hill Giant" : "Akrasan Squire", q);
      if (mode.equals("furnace")) t.addCard("Furnace of Rath", q);
      t.finishSpyAction(g);
      System.out.println(
          "TRACE fidelity-damage-"
              + mode
              + "|"
              + ComputerUtil.predictNextCombatsRemainingLife(p, true, true, 0, null)
              + "|"
              + ComputerUtil.predictNextCombatsDanger(p, p.getOpponents()));
    }
  }
}
