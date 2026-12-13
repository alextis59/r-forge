import forge.card.MagicColor;
import forge.card.mana.*;
import forge.game.mana.ManaCostBeingPaid;

class ConvokeBench {
    static final String[] COSTS = {"1 W W","1 W G","2 R B","3 U G"};
    static final byte[] COLORS = {MagicColor.WHITE,MagicColor.BLUE,MagicColor.BLACK,
        MagicColor.RED,MagicColor.GREEN,MagicColor.COLORLESS};
    static volatile long sink;
    static long workload(int count) {
        int state=42;
        long sum=0;
        for(int i=0;i<count;i++) {
            state=state*1664525+1013904223;
            var cost=new ManaCostBeingPaid(new ManaCost(new ManaCostParser(COSTS[(state>>>24)&3])));
            for (int shift=0;shift<=12;shift+=4) {
                cost.payManaViaConvoke(COLORS[Integer.remainderUnsigned(state>>>shift,6)]);
                sum+=cost.getConvertedManaCost();
            }
        }
        return sum;
    }
    public static void main(String[] args) {
        int n=Integer.parseInt(args[0]);
        for(int i=0;i<4;i++) sink=workload(n);
        for(int i=0;i<7;i++) {
            long start=System.nanoTime();
            sink=workload(n);
            System.out.println((System.nanoTime()-start)+" "+sink);
        }
    }
}
