import ij.IJ;
import ij.Prefs;
import ij.ImagePlus;
import ij.ImageStack;
import ij.gui.Line;
import ij.gui.OvalRoi;
import ij.gui.PolygonRoi;
import ij.io.RoiEncoder;
import ij.io.RoiDecoder;
import ij.gui.Roi;
import ij.io.FileSaver;
import ij.measure.Calibration;
import ij.measure.Measurements;
import ij.process.AutoThresholder;
import ij.process.ByteProcessor;
import ij.process.ImageStatistics;
import ij.process.ColorProcessor;
import ij.process.FloatProcessor;
import ij.process.Blitter;
import ij.process.ShortProcessor;
import ij.plugin.ZProjector;
import ij.plugin.LutLoader;
import ij.plugin.ContrastEnhancer;
import ij.plugin.filter.GaussianBlur;
import ij.plugin.filter.RankFilters;

import java.nio.file.Path;
import java.util.Locale;

public final class ImageJReference {
    private static final int[][] SLICES = {
        {0, 100, 700, 65535, 900, 1000, 40000, 50000, 1000, 2200, 4500, 32768},
        {65535, 33000, 0, 12, 500, 3000, 5, 6, 12345, 43210, 65520, 20}
    };

    public static void main(String[] args) {
        Locale.setDefault(Locale.ROOT);
        Path folder = Path.of(args[1]);
        if (args[0].equals("hyper_crop_overlay_generate")) {
            ImageStack stack=new ImageStack(8,8); for(int i=0;i<4;i++) stack.addSlice(new ByteProcessor(8,8));
            ImagePlus imp=new ImagePlus("crop",stack); imp.setDimensions(2,1,2); imp.setOpenAsHyperStack(true);
            ij.gui.Overlay overlay=new ij.gui.Overlay();
            Roi inside=new Roi(3,3,2,2); inside.setName("inside"); inside.setStrokeColor(java.awt.Color.RED); overlay.add(inside);
            Roi partial=new Roi(5,3,2,2); partial.setName("partial"); overlay.add(partial);
            Roi outside=new Roi(0,0,1,1); outside.setName("outside"); overlay.add(outside);
            Roi oval=new OvalRoi(3,3,2,2); oval.setName("oval"); overlay.add(oval);
            Roi polygon=new PolygonRoi(new int[]{2,5,5,2},new int[]{2,2,5,5},4,Roi.POLYGON); polygon.setName("polygon"); overlay.add(polygon);
            Roi line=new Line(2,3,5,4); line.setName("line"); overlay.add(line);
            Roi crossleft=new Roi(1,3,2,2); crossleft.setName("crossleft"); overlay.add(crossleft);
            Roi crosstop=new OvalRoi(3,1,2,2); crosstop.setName("crosstop"); overlay.add(crosstop);
            Roi crosspoly=new PolygonRoi(new int[]{1,4,4},new int[]{1,1,4},3,Roi.POLYGON); crosspoly.setName("crosspoly"); overlay.add(crosspoly);
            Roi crossline=new Line(1,3,4,3); crossline.setName("crossline"); overlay.add(crossline);
            imp.setOverlay(overlay);
            if(!new FileSaver(imp).saveAsTiffStack(folder.resolve("java-crop-source.tif").toString())) throw new AssertionError("save source");
            imp.setRoi(new Roi(2,2,4,4));
            ImagePlus result=new ij.plugin.Duplicator().run(imp,1,2,1,1,1,2);
            if(!new FileSaver(result).saveAsTiffStack(folder.resolve("java-crop-overlay.tif").toString())) throw new AssertionError("save crop");
            return;
        }
        if (args[0].equals("hyper_crop_overlay_verify")) {
            ImagePlus a=new ij.io.Opener().openImage(folder.resolve("java-crop-overlay.tif").toString());
            ImagePlus b=new ij.io.Opener().openImage(folder.resolve("rust-crop-overlay.tif").toString());
            if(a==null || b==null || a.getOverlay()==null || b.getOverlay()==null || a.getOverlay().size()!=b.getOverlay().size()) throw new AssertionError("overlay count");
            for(int i=0;i<a.getOverlay().size();i++) {
                Roi x=a.getOverlay().get(i), y=b.getOverlay().get(i);
                if(!x.getName().equals(y.getName()) || x.getType()!=y.getType() || !x.getBounds().equals(y.getBounds())) throw new AssertionError("overlay geometry "+i+" "+x.getBounds()+" "+y.getBounds());
                java.awt.Polygon p=x.getPolygon(), q=y.getPolygon();
                if(p.npoints!=q.npoints) throw new AssertionError("overlay points "+i);
                for(int j=0;j<p.npoints;j++) if(p.xpoints[j]!=q.xpoints[j] || p.ypoints[j]!=q.ypoints[j]) throw new AssertionError("overlay vertices "+i);
            }
            return;
        }
        if (args[0].equals("hyper_subset_generate")) {
            ImageStack stack = new ImageStack(2,2);
            for (int i=0;i<18;i++) stack.addSlice(new ByteProcessor(2,2,new byte[]{(byte)i,(byte)(i+1),(byte)(i+2),(byte)(i+3)},null));
            ImagePlus imp = new ImagePlus("hyper",stack); imp.setDimensions(3,3,2); imp.setOpenAsHyperStack(true);
            ImagePlus result = new ij.plugin.Duplicator().run(imp,2,3,2,3,2,2);
            if (!new FileSaver(result).saveAsTiffStack(folder.resolve("java-hyper-subset.tif").toString())) throw new AssertionError("save subset");
            return;
        }
        if (args[0].equals("hyper_subset_verify")) {
            ImagePlus imp = new ij.io.Opener().openImage(folder.resolve("rust-hyper-subset.tif").toString());
            if (imp==null || imp.getNChannels()!=2 || imp.getNSlices()!=2 || imp.getNFrames()!=1) throw new AssertionError("hyper subset dimensions");
            int[] pages={13,14,16,17};
            for(int i=0;i<pages.length;i++) for(int p=0;p<4;p++) if(imp.getStack().getProcessor(i+1).get(p)!=pages[i]+p) throw new AssertionError("hyper subset pixels");
            return;
        }
        if (args[0].equals("overlay_tiff_generate")) {
            ImageStack stack = new ImageStack(4, 4);
            for (int i=0; i<4; i++) stack.addSlice(new ByteProcessor(4, 4));
            ImagePlus imp = new ImagePlus("overlay", stack);
            imp.setDimensions(2, 2, 1); imp.setOpenAsHyperStack(true);
            ij.gui.Overlay overlay = new ij.gui.Overlay();
            Roi a = new Roi(0,0,2,2); a.setName("all"); a.setFillColor(new java.awt.Color(30,200,100,90)); a.setStrokeColor(new java.awt.Color(20,80,200,180)); a.setStrokeWidth(2.5); overlay.add(a);
            Roi b = new Roi(1,1,2,2); b.setName("bound"); b.setPosition(2,2,1); b.setFillColor(java.awt.Color.BLUE); b.setStrokeColor(java.awt.Color.RED); b.setUnscalableStrokeWidth(0.5); overlay.add(b);
            imp.setOverlay(overlay);
            if (!new FileSaver(imp).saveAsTiffStack(folder.resolve("java-overlay.tif").toString())) throw new RuntimeException("cannot save overlay TIFF");
            return;
        }
        if (args[0].equals("overlay_tiff_verify")) {
            ImagePlus imp = new ij.io.Opener().openImage(folder.resolve("rust-overlay.tif").toString());
            ij.gui.Overlay overlay = imp==null ? null : imp.getOverlay();
            if (overlay==null || overlay.size()!=2) throw new AssertionError("overlay count");
            Roi a = overlay.get(0), b = overlay.get(1);
            if (!a.getBounds().equals(new java.awt.Rectangle(0,0,2,2)) || !b.getBounds().equals(new java.awt.Rectangle(1,1,2,2))) throw new AssertionError("overlay geometry");
            if (b.getCPosition()!=2 || b.getZPosition()!=2 || b.getTPosition()!=1) throw new AssertionError("overlay position");
            if (a.getStrokeColor().getRGB()!=new java.awt.Color(20,80,200,180).getRGB() || a.getStrokeWidth()!=2.5 || !a.getScaleStrokeWidth()) throw new AssertionError("first overlay style");
            if (b.getStrokeColor().getRGB()!=java.awt.Color.RED.getRGB() || b.getStrokeWidth()!=0.5 || b.getScaleStrokeWidth()) throw new AssertionError("second overlay style");
            if (a.getFillColor().getRGB()!=new java.awt.Color(30,200,100,90).getRGB() || b.getFillColor().getRGB()!=java.awt.Color.BLUE.getRGB()) throw new AssertionError("overlay fill");
            return;
        }
        if (args[0].equals("roi_tiff_generate")) {
            ImagePlus imp = new ImagePlus("ROI", new ByteProcessor(4,4));
            Roi roi = new Roi(1,1,2,2); roi.setName("embedded"); imp.setRoi(roi);
            if (!new FileSaver(imp).saveAsTiff(folder.resolve("java-roi-metadata.tif").toString())) throw new RuntimeException("cannot save ROI TIFF");
            return;
        }
        if (args[0].equals("roi_tiff_verify")) {
            ImagePlus imp = new ij.io.Opener().openImage(folder.resolve("rust-roi-metadata.tif").toString());
            Roi roi = imp==null ? null : imp.getRoi();
            if (roi==null || !roi.getBounds().equals(new java.awt.Rectangle(1,1,2,2))) throw new AssertionError("embedded ROI mismatch");
            return;
        }
        if (args[0].equals("composite_tiff_generate")) {
            ImageStack stack = new ImageStack(2, 1);
            for (int i=0; i<4; i++) stack.addSlice(new ShortProcessor(2, 1, new short[]{(short)(100+i), (short)(200+i)}, null));
            ImagePlus imp = new ImagePlus("composite metadata", stack);
            imp.setDimensions(2, 2, 1);
            ij.CompositeImage ci = new ij.CompositeImage(imp, ij.CompositeImage.COMPOSITE);
            ci.setChannelLut(ij.process.LUT.createLutFromColor(java.awt.Color.magenta), 1);
            ci.setChannelLut(ij.process.LUT.createLutFromColor(java.awt.Color.cyan), 2);
            ci.setPosition(1,1,1); ci.setDisplayRange(100,2000);
            ci.setPosition(2,1,1); ci.setDisplayRange(500,3000);
            if (!new FileSaver(ci).saveAsTiffStack(folder.resolve("java-composite-metadata.tif").toString())) throw new RuntimeException("cannot save composite TIFF");
            return;
        }
        if (args[0].equals("composite_tiff_verify")) {
            ImagePlus imp = new ij.io.Opener().openImage(folder.resolve("rust-composite-metadata.tif").toString());
            if (!(imp instanceof ij.CompositeImage)) throw new AssertionError("not composite");
            ij.CompositeImage ci = (ij.CompositeImage)imp;
            ij.process.LUT first = ci.getChannelLut(1), second = ci.getChannelLut(2);
            if (first.min!=100 || first.max!=2000 || second.min!=500 || second.max!=3000) throw new AssertionError("display ranges");
            if ((first.getRGB(255)&0xffffff)!=0xff00ff || (second.getRGB(255)&0xffffff)!=0x00ffff) throw new AssertionError("channel LUTs");
            Roi roi = ci.getRoi();
            if (roi==null || roi.getCPosition()!=2 || roi.getZPosition()!=2 || roi.getTPosition()!=1) throw new AssertionError("composite ROI position: "+(roi==null?"null":roi.getCPosition()+","+roi.getZPosition()+","+roi.getTPosition()));
            return;
        }
        if (args[0].equals("composite_generate")) {
            ImageStack stack = new ImageStack(2, 1);
            for (byte[] pixels : new byte[][]{{100,(byte)255},{(byte)200,80},{10,20},{30,40}})
                stack.addSlice(new ByteProcessor(2, 1, pixels, null));
            ImagePlus imp = new ImagePlus("composite", stack);
            imp.setDimensions(2, 1, 2);
            ij.CompositeImage composite = new ij.CompositeImage(imp, ij.CompositeImage.COMPOSITE);
            composite.setChannelLut(ij.process.LUT.createLutFromColor(java.awt.Color.red), 1);
            composite.setChannelLut(ij.process.LUT.createLutFromColor(java.awt.Color.green), 2);
            try (java.io.DataOutputStream out = new java.io.DataOutputStream(new java.io.BufferedOutputStream(java.nio.file.Files.newOutputStream(folder.resolve("java-composite.bin"))))) {
                for (int t=1;t<=2;t++) {
                    composite.setPosition(1, 1, t);
                    composite.updateImage();
                    int[] pixels = new int[2];
                    java.awt.image.PixelGrabber grab = new java.awt.image.PixelGrabber(composite.getImage(), 0, 0, 2, 1, pixels, 0, 2);
                    if (!grab.grabPixels()) throw new RuntimeException("cannot obtain composite pixels");
                    for (int pixel : pixels) out.writeInt(pixel);
                }
            } catch (Exception e) { throw new RuntimeException(e); }
            return;
        }
        if (args[0].equals("hyperstack_generate")) {
            ImageStack stack = new ImageStack(2, 2);
            for (int i=0; i<12; i++) stack.addSlice(new ByteProcessor(2, 2, new byte[]{(byte)i, (byte)(i+1), (byte)(i+2), (byte)(i+3)}, null));
            ImagePlus imp = new ImagePlus("hyperstack", stack);
            imp.setDimensions(2, 3, 2);
            imp.setOpenAsHyperStack(true);
            if (!new FileSaver(imp).saveAsTiffStack(folder.resolve("java-hyperstack.tif").toString())) throw new RuntimeException("cannot save hyperstack");
            try (java.io.DataOutputStream out = new java.io.DataOutputStream(new java.io.BufferedOutputStream(java.nio.file.Files.newOutputStream(folder.resolve("java-hyper-projection.bin"))))) {
                imp.setPosition(1, 1, 2);
                for (String method : new String[]{"max", "min", "avg", "sum", "sd", "median"}) for (boolean all : new boolean[]{false, true}) {
                    ImagePlus result = ZProjector.run(imp, method + (all ? " all" : ""), 1, 3);
                    if (result==null) throw new RuntimeException("projection failed: "+method);
                    out.writeInt(result.getNChannels()); out.writeInt(result.getNSlices()); out.writeInt(result.getNFrames());
                    for (int page=1; page<=result.getStackSize(); page++)
                        for (int i=0; i<4; i++) out.writeFloat(result.getStack().getProcessor(page).getf(i));
                }
            } catch (Exception e) { throw new RuntimeException(e); }
            return;
        }
        if (args[0].equals("hyperstack_inspect")) {
            ImagePlus imp = new ij.io.Opener().openImage(folder.resolve("rust-hyperstack.tif").toString());
            if (imp==null || imp.getNChannels()!=2 || imp.getNSlices()!=3 || imp.getNFrames()!=2 || imp.getStackSize()!=12) throw new RuntimeException("incorrect hyperstack dimensions");
            for (int i=1;i<=12;i++) if (imp.getStack().getProcessor(i).get(0)!=(i-1)) throw new RuntimeException("incorrect page "+i);
            return;
        }
        if (args[0].equals("color_calculator_generate")) {
            try (java.io.DataOutputStream out = new java.io.DataOutputStream(new java.io.BufferedOutputStream(java.nio.file.Files.newOutputStream(folder.resolve("java-color-calculator.bin"))))) {
                for (int mode : new int[]{Blitter.ADD, Blitter.SUBTRACT, Blitter.MULTIPLY, Blitter.DIVIDE, Blitter.AVERAGE, Blitter.DIFFERENCE, Blitter.MIN, Blitter.MAX, Blitter.AND, Blitter.OR, Blitter.XOR, Blitter.COPY, Blitter.COPY_ZERO_TRANSPARENT}) {
                    ColorProcessor a = new ColorProcessor(4, 1, new int[]{0xff0a80ff, 0xff007f00, 0xffffffff, 0xff010203});
                    ColorProcessor b = new ColorProcessor(4, 1, new int[]{0xff041000, 0xff0000ff, 0xff020202, 0xff000000});
                    a.copyBits(b, 0, 0, mode);
                    for (int pixel : (int[])a.getPixels()) out.writeInt(pixel);
                }
            } catch (Exception e) { throw new RuntimeException(e); }
            return;
        }
        if (args[0].equals("gif_reference_generate")) {
            try (java.io.DataOutputStream out=new java.io.DataOutputStream(new java.io.BufferedOutputStream(java.nio.file.Files.newOutputStream(folder.resolve("java-gif-reference.bin"))))) {
                for(String name:new String[]{"Windows/ImageJ-Rust/upstream/tests/data/blobs.gif","Windows/ImageJ-Rust/upstream/images/microscope.gif"}) {
                    ij.plugin.GIF_Reader imp=new ij.plugin.GIF_Reader();imp.run(name);
                    out.writeInt(imp.getWidth());out.writeInt(imp.getHeight());out.writeInt(imp.getStackSize());out.writeInt(imp.getBitDepth());
                    for(int page=1;page<=imp.getStackSize();page++) {
                        ij.process.ImageProcessor ip=imp.getStack().getProcessor(page);
                        for(int i=0;i<imp.getWidth()*imp.getHeight();i++)out.writeInt(ip.get(i));
                        if(ip.getColorModel() instanceof java.awt.image.IndexColorModel cm) {
                            out.writeBoolean(true);for(int i=0;i<256;i++)out.writeInt(cm.getRGB(i));
                        } else out.writeBoolean(false);
                    }
                }
            } catch(Exception e) {throw new RuntimeException(e);}
            return;
        }
        if (args[0].equals("z_profile_generate")) {
            try (java.io.DataOutputStream out=new java.io.DataOutputStream(new java.io.BufferedOutputStream(java.nio.file.Files.newOutputStream(folder.resolve("java-z-profile.bin"))))) {
                int w=5,h=4;
                for(int depth=0;depth<3;depth++)for(int region=0;region<5;region++)for(boolean calibrated:new boolean[]{false,true})for(boolean limit:new boolean[]{false,true})for(boolean interpolate:new boolean[]{false,true}) {
                    ImageStack stack=new ImageStack(w,h);
                    for(int page=0;page<4;page++) {
                        if(depth==0){byte[] p=new byte[w*h];for(int i=0;i<p.length;i++)p[i]=(byte)((i*17+page*33)%256);stack.addSlice(new ByteProcessor(w,h,p,null));}
                        else if(depth==1){float[] p=new float[w*h];for(int i=0;i<p.length;i++)p[i]=i%7==3?Float.NaN:(float)(i*3.25+page*2);stack.addSlice(new FloatProcessor(w,h,p));}
                        else {int[] p=new int[w*h];for(int i=0;i<p.length;i++)p[i]=0xff000000|(((i*37+page)%256)<<16)|(((i*11+2)%256)<<8)|((i*19+3)%256);stack.addSlice(new ColorProcessor(w,h,p));}
                    }
                    ImagePlus imp=new ImagePlus("Z",stack);if(calibrated){Calibration c=imp.getCalibration();c.pixelWidth=0.5;c.pixelHeight=0.25;c.pixelDepth=1.25;c.setUnit("um");}
                    switch(region){case 1:imp.setRoi(new Roi(1,1,3,2));break;case 2:imp.setRoi(new OvalRoi(1,0,3,4));break;
                        case 3:imp.setRoi(new PolygonRoi(new int[]{0,4,3,1},new int[]{0,1,4,3},4,Roi.POLYGON));break;case 4:imp.setRoi(new Line(0,1,4,3));break;}
                    if(depth<2)imp.getProcessor().setThreshold(20,120,ij.process.ImageProcessor.NO_LUT_UPDATE);
                    ij.plugin.filter.Analyzer.setMeasurements(Measurements.MEAN|(limit?Measurements.LIMIT:0));ij.gui.PlotWindow.interpolate=interpolate;
                    ij.gui.Plot plot=ij.plugin.ZAxisProfiler.getPlot(imp,"z-axis");float[] xs=plot.getXValues(),ys=plot.getYValues();
                    out.writeInt(xs.length);for(int i=0;i<xs.length;i++){out.writeFloat(xs[i]);out.writeFloat(ys[i]);}
                }
            } catch(Exception e) {throw new RuntimeException(e);}
            return;
        }
        if (args[0].equals("line_interpolation_generate")) {
            try (java.io.DataOutputStream out=new java.io.DataOutputStream(new java.io.BufferedOutputStream(java.nio.file.Files.newOutputStream(folder.resolve("java-line-interpolation.bin"))))) {
                int[][] dimensions={{8,7},{1,7},{8,1},{1,1}};
                for(int[] dim:dimensions)for(int depth=0;depth<4;depth++)for(int line=0;line<4;line++) {
                    int w=dim[0],h=dim[1];ij.process.ImageProcessor ip;
                    if(depth==0){byte[] p=new byte[w*h];for(int i=0;i<p.length;i++)p[i]=(byte)((i*37+11)%256);ip=new ByteProcessor(w,h,p,null);}
                    else if(depth==1){short[] p=new short[w*h];for(int i=0;i<p.length;i++)p[i]=(short)((i*1301+511)%65536);ip=new ShortProcessor(w,h,p,null);}
                    else if(depth==2){float[] p=new float[w*h];for(int i=0;i<p.length;i++)p[i]=i%7==3?Float.NaN:(float)(i*0.125-2.5);ip=new FloatProcessor(w,h,p);}
                    else {int[] p=new int[w*h];for(int i=0;i<p.length;i++)p[i]=0xff000000|(((i*37+1)%256)<<16)|(((i*11+2)%256)<<8)|((i*19+3)%256);ip=new ColorProcessor(w,h,p);}
                    int x1=line==1?w-1:0,y1=line==2?h-1:0,x2=line==1?0:w-1,y2=line==2?0:h-1;
                    if(line==3){x1=w/2;y1=h/2;x2=x1;y2=y1;}
                    ip.setInterpolate(true);double[] values=ip.getLine(x1,y1,x2,y2);out.writeInt(values.length);for(double value:values)out.writeDouble(value);
                }
            } catch(Exception e) {throw new RuntimeException(e);}
            return;
        }
        if (args[0].equals("rectangle_profile_generate")) {
            try (java.io.DataOutputStream out=new java.io.DataOutputStream(new java.io.BufferedOutputStream(java.nio.file.Files.newOutputStream(folder.resolve("java-rectangle-profile.bin"))))) {
                int w=8,h=7;
                for(int depth=0;depth<4;depth++)for(int region=0;region<3;region++)for(boolean vertical:new boolean[]{false,true}) {
                    ij.process.ImageProcessor ip;
                    if(depth==0){byte[] p=new byte[w*h];for(int i=0;i<p.length;i++)p[i]=(byte)((i*37+11)%256);ip=new ByteProcessor(w,h,p,null);}
                    else if(depth==1){short[] p=new short[w*h];for(int i=0;i<p.length;i++)p[i]=(short)((i*1301+511)%65536);ip=new ShortProcessor(w,h,p,null);}
                    else if(depth==2){float[] p=new float[w*h];for(int i=0;i<p.length;i++)p[i]=i%w==5?Float.NaN:(float)(i*0.125-2.5);ip=new FloatProcessor(w,h,p);}
                    else {int[] p=new int[w*h];for(int i=0;i<p.length;i++)p[i]=0xff000000|(((i*37+1)%256)<<16)|(((i*11+2)%256)<<8)|((i*19+3)%256);ip=new ColorProcessor(w,h,p);}
                    ImagePlus imp=new ImagePlus("profile",ip);Calibration cal=imp.getCalibration();cal.pixelWidth=0.5;cal.pixelHeight=0.25;cal.setUnit("um");
                    if(region==0)imp.setRoi(new Roi(1,1,6,5));else if(region==1)imp.setRoi(new Roi(5,1,1,5));else imp.setRoi(new Roi(1,2,6,1));
                    double[] values=new ij.gui.ProfilePlot(imp,vertical).getProfile();out.writeInt(values.length);for(double value:values)out.writeDouble(value);
                }
            } catch(Exception e) {throw new RuntimeException(e);}
            return;
        }
        if (args[0].equals("particle_stack_generate")) {
            try (java.io.DataOutputStream out=new java.io.DataOutputStream(new java.io.BufferedOutputStream(java.nio.file.Files.newOutputStream(folder.resolve("java-particle-stack.bin"))))) {
                int w=8,h=6;byte[][] p=new byte[3][w*h];
                p[0][1+w]=(byte)200;p[0][2+w]=(byte)210;p[0][6+4*w]=(byte)220;
                p[2][2+2*w]=(byte)230;p[2][3+2*w]=(byte)240;p[2][3+3*w]=(byte)250;
                ij.measure.ResultsTable rt=new ij.measure.ResultsTable(),summary=new ij.measure.ResultsTable();
                for(int page=0;page<3;page++) {
                    ByteProcessor ip=new ByteProcessor(w,h,p[page].clone(),null);ip.setThreshold(100,255,ij.process.ImageProcessor.NO_LUT_UPDATE);
                    ImagePlus imp=new ImagePlus("stack",ip);Calibration cal=imp.getCalibration();cal.pixelWidth=0.5;cal.pixelHeight=0.5;cal.setUnit("um");
                    ij.plugin.filter.ParticleAnalyzer.setSummaryTable(summary);
                    int options=ij.plugin.filter.ParticleAnalyzer.SHOW_ROI_MASKS|ij.plugin.filter.ParticleAnalyzer.DISPLAY_SUMMARY;
                    ij.plugin.filter.ParticleAnalyzer analyzer=new ij.plugin.filter.ParticleAnalyzer(options,Measurements.AREA|Measurements.MEAN|Measurements.PERIMETER|Measurements.SHAPE_DESCRIPTORS,rt,0,Double.POSITIVE_INFINITY);
                    analyzer.setHideOutputImage(true);int before=rt.size();if(!analyzer.analyze(imp))throw new AssertionError("ParticleAnalyzer failed");
                    out.writeInt(rt.size()-before);for(int i=before;i<rt.size();i++)for(String name:new String[]{"Area","Mean","Perim.","Circ."})out.writeDouble(rt.getValue(name,i));
                    for(String name:new String[]{"Count","Total Area","Average Size","%Area"})out.writeDouble(summary.getValue(name,page));
                    ij.process.ImageProcessor mask=analyzer.getOutputImage().getProcessor();for(int i=0;i<w*h;i++)out.writeShort(mask.get(i));
                }
            } catch(Exception e) {throw new RuntimeException(e);}
            return;
        }
        if (args[0].equals("roi_position_generate")) {
            try {
                for(int i=0;i<3;i++) {Roi roi=new Roi(2,3,5,6);roi.setName("position-"+i);roi.setPosition(i==0?0:i==1?1:7);new RoiEncoder(folder.resolve("java-position-"+i+".roi").toString()).write(roi);}
                Roi zOnly=new Roi(2,3,5,6);zOnly.setName("z-only");zOnly.setPosition(0,4,0);new RoiEncoder(folder.resolve("java-position-z.roi").toString()).write(zOnly);
                Roi hyper=new Roi(2,3,5,6);hyper.setName("hyper");hyper.setPosition(1,4,2);new RoiEncoder(folder.resolve("java-position-hyper.roi").toString()).write(hyper);
            } catch(Exception e) {throw new RuntimeException(e);}
            return;
        }
        if (args[0].equals("roi_position_verify")) {
            try {
                for(int i=0;i<3;i++){Roi roi=new RoiDecoder(folder.resolve("rust-position-"+i+".roi").toString()).getRoi();int expected=i==0?0:i==1?1:7;if(roi.getPosition()!=expected)throw new AssertionError("position="+roi.getPosition()+" expected="+expected);}
                Roi z = new RoiDecoder(folder.resolve("rust-position-z.roi").toString()).getRoi();
                Roi hyper = new RoiDecoder(folder.resolve("rust-position-hyper.roi").toString()).getRoi();
                if (z.getCPosition()!=0 || z.getZPosition()!=4 || z.getTPosition()!=0) throw new AssertionError("z position");
                if (hyper.getCPosition()!=1 || hyper.getZPosition()!=4 || hyper.getTPosition()!=2) throw new AssertionError("hyper position");
            } catch(Exception e) {throw new RuntimeException(e);}
            return;
        }
        if (args[0].equals("oval_feret_generate")) {
            try (java.io.DataOutputStream out=new java.io.DataOutputStream(new java.io.BufferedOutputStream(java.nio.file.Files.newOutputStream(folder.resolve("java-oval-feret.bin"))))) {
                java.util.Random rng=new java.util.Random(41171);
                for(int sample=0;sample<120;sample++) {
                    int x=rng.nextInt(5),y=rng.nextInt(5),w=1+rng.nextInt(35),h=1+rng.nextInt(35);
                    out.writeInt(x);out.writeInt(y);out.writeInt(w);out.writeInt(h);
                    for(int calibration=0;calibration<3;calibration++) {
                        ImagePlus imp=new ImagePlus("oval",new ByteProcessor(45,45));imp.setRoi(new OvalRoi(x,y,w,h));
                        if(calibration!=0){Calibration c=imp.getCalibration();c.pixelWidth=0.3;c.pixelHeight=calibration==1?0.3:0.8;c.setUnit("um");}
                        ij.measure.ResultsTable rt=new ij.measure.ResultsTable();
                        new ij.plugin.filter.Analyzer(imp,Measurements.AREA|Measurements.FERET|Measurements.SHAPE_DESCRIPTORS,rt).measure();
                        for(String name:new String[]{"Feret","FeretX","FeretY","FeretAngle","MinFeret","Solidity"})out.writeDouble(rt.getValue(name,0));
                    }
                }
            } catch(Exception e) {throw new RuntimeException(e);}
            return;
        }
        if (args[0].equals("oval_outline_generate")) {
            try (java.io.DataOutputStream out=new java.io.DataOutputStream(new java.io.BufferedOutputStream(java.nio.file.Files.newOutputStream(folder.resolve("java-oval-outline.bin"))))) {
                for(int w=1;w<=30;w++)for(int h=1;h<=30;h++)for(int x:new int[]{0,3,150}) {
                    ij.process.FloatPolygon p=new OvalRoi(x,2,w,h).getFloatPolygon();out.writeInt(p.npoints);
                    for(int i=0;i<p.npoints;i++){out.writeFloat(p.xpoints[i]);out.writeFloat(p.ypoints[i]);}
                }
            } catch(Exception e) {throw new RuntimeException(e);}
            return;
        }
        if (args[0].equals("region_shape_generate")) {
            try (java.io.DataOutputStream out=new java.io.DataOutputStream(new java.io.BufferedOutputStream(java.nio.file.Files.newOutputStream(folder.resolve("java-region-shape.bin"))))) {
                for(int region=0;region<5;region++)for(int cal=0;cal<3;cal++)for(boolean limit:new boolean[]{false,true}) {
                    int w=20,h=15;byte[] p=new byte[w*h];for(int y=0;y<h;y++)for(int x=0;x<w;x++)p[x+y*w]=(byte)((x*11+y*17+x*y*3)%256);
                    ByteProcessor ip=new ByteProcessor(w,h,p,null);ip.setThreshold(80,180,ij.process.ImageProcessor.NO_LUT_UPDATE);
                    ImagePlus imp=new ImagePlus("shape",ip);
                    if(cal!=0){Calibration scale=imp.getCalibration();scale.pixelWidth=0.5;scale.pixelHeight=cal==1?0.5:0.25;scale.setUnit("um");}
                    switch(region) {
                        case 1:imp.setRoi(new Roi(2,3,7,5));break;
                        case 2:imp.setRoi(new OvalRoi(2,3,7,5));break;
                        case 3:imp.setRoi(new PolygonRoi(new int[]{1,9,12,4},new int[]{1,2,9,11},4,Roi.POLYGON));break;
                        case 4:imp.setRoi(new PolygonRoi(new int[]{2,9,9,7,7,2},new int[]{2,2,8,8,5,5},6,Roi.POLYGON));break;
                    }
                    ij.measure.ResultsTable rt=new ij.measure.ResultsTable();int m=Measurements.AREA|Measurements.PERIMETER|Measurements.ELLIPSE|Measurements.SHAPE_DESCRIPTORS|Measurements.CENTROID|Measurements.FERET|(limit?Measurements.LIMIT:0);
                    new ij.plugin.filter.Analyzer(imp,m,rt).measure();
                    for(String name:new String[]{"Area","Perim.","Circ.","Major","Minor","Angle","AR","Round","X","Y","Feret","FeretX","FeretY","FeretAngle","MinFeret","Solidity"})out.writeDouble(rt.getValue(name,0));
                }
            } catch(Exception e) {throw new RuntimeException(e);}
            return;
        }
        if (args[0].equals("measurement_bounds_generate")) {
            try (java.io.DataOutputStream out=new java.io.DataOutputStream(new java.io.BufferedOutputStream(java.nio.file.Files.newOutputStream(folder.resolve("java-measurement-bounds.bin"))))) {
                for(int region=0;region<7;region++) {
                    ImagePlus imp=new ImagePlus("bounds",new ByteProcessor(20,15));
                    Calibration cal=imp.getCalibration();cal.pixelWidth=0.7;cal.pixelHeight=0.4;cal.setUnit("um");
                    switch(region) {
                        case 1: imp.setRoi(new Roi(2,3,7,5)); break;
                        case 2: imp.setRoi(new OvalRoi(2,3,7,5)); break;
                        case 3: imp.setRoi(new PolygonRoi(new int[]{1,9,12,4},new int[]{1,2,9,11},4,Roi.POLYGON)); break;
                        case 4: imp.setRoi(new Line(2,3,9,8)); break;
                        case 5: imp.setRoi(new Line(9,8,2,3)); break;
                        case 6: imp.setRoi(new Line(5,2,5,8)); break;
                    }
                    ij.measure.ResultsTable rt=new ij.measure.ResultsTable();
                    new ij.plugin.filter.Analyzer(imp,Measurements.AREA|Measurements.RECT,rt).measure();
                    for(String name:new String[]{"BX","BY","Width","Height"})out.writeDouble(rt.getValue(name,0));
                }
            } catch(Exception e) {throw new RuntimeException(e);}
            return;
        }
        if (args[0].equals("particle_ellipse_generate")) {
            try (java.io.DataOutputStream out=new java.io.DataOutputStream(new java.io.BufferedOutputStream(java.nio.file.Files.newOutputStream(folder.resolve("java-particle-ellipse.bin"))))) {
                java.util.Random rng=new java.util.Random(71401);
                for(int sample=0;sample<60;sample++) {
                    int w=12+rng.nextInt(40),h=12+rng.nextInt(40);byte[] p=new byte[w*h];
                    for(int c=0;c<9;c++) {
                        int cx=rng.nextInt(w),cy=rng.nextInt(h),rx=1+rng.nextInt(9),ry=1+rng.nextInt(9);boolean erase=rng.nextInt(5)==0;
                        for(int y=0;y<h;y++)for(int x=0;x<w;x++)if((x-cx)*(x-cx)/(double)(rx*rx)+(y-cy)*(y-cy)/(double)(ry*ry)<=1)p[x+y*w]=(byte)(erase?0:255);
                    }
                    out.writeInt(w);out.writeInt(h);out.write(p);
                    for(boolean holes:new boolean[]{false,true})for(int cal=0;cal<3;cal++) {
                        ByteProcessor ip=new ByteProcessor(w,h,p.clone(),null);ip.setThreshold(255,255,ij.process.ImageProcessor.NO_LUT_UPDATE);
                        ImagePlus imp=new ImagePlus("ellipse",ip);
                        if(cal!=0){Calibration scale=imp.getCalibration();scale.pixelWidth=0.5;scale.pixelHeight=cal==1?0.5:0.25;scale.setUnit("um");}
                        ij.measure.ResultsTable rt=new ij.measure.ResultsTable();int options=holes?ij.plugin.filter.ParticleAnalyzer.INCLUDE_HOLES:0;
                        int measures=Measurements.AREA|Measurements.ELLIPSE|Measurements.SHAPE_DESCRIPTORS|Measurements.CENTROID;
                        ij.plugin.filter.ParticleAnalyzer analyzer=new ij.plugin.filter.ParticleAnalyzer(options,measures,rt,0,Double.POSITIVE_INFINITY);
                        if(!analyzer.analyze(imp))throw new AssertionError("ParticleAnalyzer failed");
                        out.writeInt(rt.size());for(int i=0;i<rt.size();i++)for(String name:new String[]{"Major","Minor","Angle","AR","Round","X","Y"})out.writeDouble(rt.getValue(name,i));
                    }
                }
            } catch(Exception e) {throw new RuntimeException(e);}
            return;
        }
        if (args[0].equals("particle_feret_generate")) {
            try (java.io.DataOutputStream out=new java.io.DataOutputStream(new java.io.BufferedOutputStream(java.nio.file.Files.newOutputStream(folder.resolve("java-particle-feret.bin"))))) {
                java.util.Random rng=new java.util.Random(7393);
                for(int sample=0;sample<75;sample++) {
                    int w=12+rng.nextInt(40),h=12+rng.nextInt(40);byte[] p=new byte[w*h];
                    for(int c=0;c<10;c++) {
                        int cx=rng.nextInt(w),cy=rng.nextInt(h),rx=1+rng.nextInt(8),ry=1+rng.nextInt(8);boolean erase=rng.nextInt(5)==0;
                        for(int y=0;y<h;y++)for(int x=0;x<w;x++)if((x-cx)*(x-cx)/(double)(rx*rx)+(y-cy)*(y-cy)/(double)(ry*ry)<=1)p[x+y*w]=(byte)(erase?0:255);
                    }
                    out.writeInt(w);out.writeInt(h);out.write(p);
                    for(boolean calibrated:new boolean[]{false,true}) {
                        ByteProcessor ip=new ByteProcessor(w,h,p.clone(),null);ip.setThreshold(255,255,ij.process.ImageProcessor.NO_LUT_UPDATE);
                        ImagePlus imp=new ImagePlus("feret",ip);if(calibrated){Calibration cal=imp.getCalibration();cal.pixelWidth=0.7;cal.pixelHeight=0.4;cal.setUnit("um");}
                        ij.measure.ResultsTable rt=new ij.measure.ResultsTable();
                        ij.plugin.filter.ParticleAnalyzer analyzer=new ij.plugin.filter.ParticleAnalyzer(0,Measurements.AREA|Measurements.FERET|Measurements.SHAPE_DESCRIPTORS|Measurements.RECT,rt,0,Double.POSITIVE_INFINITY);
                        if(!analyzer.analyze(imp))throw new AssertionError("ParticleAnalyzer failed");
                        out.writeInt(rt.size());for(int i=0;i<rt.size();i++)for(String name:new String[]{"Feret","FeretX","FeretY","FeretAngle","MinFeret","Solidity","BX","BY","Width","Height"})out.writeDouble(rt.getValue(name,i));
                    }
                }
            } catch(Exception e) {throw new RuntimeException(e);}
            return;
        }
        if (args[0].equals("particle_four_generate")) {
            try (java.io.DataOutputStream out=new java.io.DataOutputStream(new java.io.BufferedOutputStream(java.nio.file.Files.newOutputStream(folder.resolve("java-particle-four.bin"))))) {
                java.util.Random rng=new java.util.Random(19657);
                for(int sample=0;sample<65;sample++) {
                    int w=10+rng.nextInt(28),h=10+rng.nextInt(28);byte[] p=new byte[w*h];
                    if(sample<20)for(int i=0;i<p.length;i++)p[i]=(byte)(rng.nextInt(100)<40?255:0);
                    else for(int c=0;c<10;c++) {
                        int cx=rng.nextInt(w),cy=rng.nextInt(h),rx=1+rng.nextInt(7),ry=1+rng.nextInt(7);boolean erase=rng.nextInt(4)==0;
                        for(int y=0;y<h;y++)for(int x=0;x<w;x++)if((x-cx)*(x-cx)/(double)(rx*rx)+(y-cy)*(y-cy)/(double)(ry*ry)<=1)p[x+y*w]=(byte)(erase?0:255);
                    }
                    out.writeInt(w);out.writeInt(h);out.write(p);
                    ByteProcessor ip=new ByteProcessor(w,h,p.clone(),null);ip.setThreshold(255,255,ij.process.ImageProcessor.NO_LUT_UPDATE);
                    ImagePlus imp=new ImagePlus("four",ip);ij.measure.ResultsTable rt=new ij.measure.ResultsTable();
                    CaptureParticles analyzer=new CaptureParticles(ij.plugin.filter.ParticleAnalyzer.FOUR_CONNECTED|ij.plugin.filter.ParticleAnalyzer.INCLUDE_HOLES|ij.plugin.filter.ParticleAnalyzer.SHOW_ROI_MASKS,rt);
                    analyzer.setHideOutputImage(true);if(!analyzer.analyze(imp))throw new AssertionError("ParticleAnalyzer failed");
                    out.writeInt(rt.size());
                    for(int i=0;i<rt.size();i++) {
                        out.writeDouble(rt.getValue("Area",i));java.awt.Polygon poly=analyzer.rois.get(i).getPolygon();out.writeInt(poly.npoints);
                        for(int j=0;j<poly.npoints;j++){out.writeInt(poly.xpoints[j]);out.writeInt(poly.ypoints[j]);}
                    }
                    ij.process.ImageProcessor result=analyzer.getOutputImage().getProcessor();for(int i=0;i<w*h;i++)out.writeShort(result.get(i));
                }
            } catch(Exception e) {throw new RuntimeException(e);}
            return;
        }
        if (args[0].equals("particle_rois_generate")) {
            try (java.io.DataOutputStream out=new java.io.DataOutputStream(new java.io.BufferedOutputStream(java.nio.file.Files.newOutputStream(folder.resolve("java-particle-rois.bin"))))) {
                java.util.Random rng=new java.util.Random(7087);
                for(int sample=0;sample<60;sample++) {
                    int w=16+rng.nextInt(38),h=16+rng.nextInt(35);byte[] p=new byte[w*h];
                    for(int c=0;c<10;c++) {
                        int cx=rng.nextInt(w),cy=rng.nextInt(h),rx=1+rng.nextInt(8),ry=1+rng.nextInt(8);boolean erase=rng.nextInt(5)==0;
                        for(int y=0;y<h;y++)for(int x=0;x<w;x++)if((x-cx)*(x-cx)/(double)(rx*rx)+(y-cy)*(y-cy)/(double)(ry*ry)<=1)p[x+y*w]=(byte)(erase?0:255);
                    }
                    out.writeInt(w);out.writeInt(h);out.write(p);
                    for(boolean holes:new boolean[]{false,true}) {
                        ByteProcessor ip=new ByteProcessor(w,h,p.clone(),null);ip.setThreshold(255,255,ij.process.ImageProcessor.NO_LUT_UPDATE);
                        ImagePlus imp=new ImagePlus("roi",ip);ij.measure.ResultsTable rt=new ij.measure.ResultsTable();
                        CaptureParticles analyzer=new CaptureParticles(holes?ij.plugin.filter.ParticleAnalyzer.INCLUDE_HOLES:0,rt);
                        if(!analyzer.analyze(imp))throw new AssertionError("ParticleAnalyzer failed");
                        out.writeInt(analyzer.rois.size());
                        for(Roi roi:analyzer.rois) {java.awt.Polygon poly=roi.getPolygon();out.writeInt(poly.npoints);for(int j=0;j<poly.npoints;j++){out.writeInt(poly.xpoints[j]);out.writeInt(poly.ypoints[j]);}}
                    }
                }
            } catch(Exception e) {throw new RuntimeException(e);}
            return;
        }
        if (args[0].equals("particle_more_stats_generate")) {
            try (java.io.DataOutputStream out=new java.io.DataOutputStream(new java.io.BufferedOutputStream(java.nio.file.Files.newOutputStream(folder.resolve("java-particle-more-stats.bin"))))) {
                int w=22,h=12;
                for(int depth=0;depth<3;depth++)for(boolean holes:new boolean[]{false,true}) {
                    ij.process.ImageProcessor ip;
                    if(depth==0){byte[] p=new byte[w*h];java.util.Arrays.fill(p,(byte)5);ip=new ByteProcessor(w,h,p,null);}
                    else if(depth==1){short[] p=new short[w*h];java.util.Arrays.fill(p,(short)5);ip=new ShortProcessor(w,h,p,null);}
                    else {float[] p=new float[w*h];java.util.Arrays.fill(p,1000f);ip=new FloatProcessor(w,h,p);}
                    for(int y=2;y<=8;y++)for(int x=2;x<=8;x++)if(x==2||x==8||y==2||y==8)ip.setf(x,y,depth==2?(float)((x+2*y)%9-4)*1.5f:120+(x+2*y)%9);
                    for(int y=3;y<=6;y++)for(int x=14;x<=18;x++)ip.setf(x,y,depth==2?(float)((x+3*y)%11-5)*0.75f:140+(x+3*y)%11);
                    ip.setThreshold(depth==2?-100:100,depth==2?100:65535,ij.process.ImageProcessor.NO_LUT_UPDATE);
                    ImagePlus imp=new ImagePlus("statistics",ip);Calibration cal=imp.getCalibration();cal.pixelWidth=0.7;cal.pixelHeight=0.4;cal.setUnit("um");
                    ij.measure.ResultsTable rt=new ij.measure.ResultsTable();
                    int opts=holes?ij.plugin.filter.ParticleAnalyzer.INCLUDE_HOLES:0;
                    int measurements=Measurements.AREA|Measurements.MEAN|Measurements.CENTER_OF_MASS|Measurements.MEDIAN|Measurements.MODE|Measurements.SKEWNESS|Measurements.KURTOSIS;
                    ij.plugin.filter.ParticleAnalyzer analyzer=new ij.plugin.filter.ParticleAnalyzer(opts,measurements,rt,0,Double.POSITIVE_INFINITY);
                    if(!analyzer.analyze(imp))throw new AssertionError("ParticleAnalyzer failed");
                    out.writeInt(rt.size());for(int i=0;i<rt.size();i++)for(String name:new String[]{"Area","Mean","XM","YM","Median","Mode","Skew","Kurt"})out.writeDouble(rt.getValue(name,i));
                }
            } catch(Exception e) {throw new RuntimeException(e);}
            return;
        }
        if (args[0].equals("particle_holes_depth_generate")) {
            try (java.io.DataOutputStream out=new java.io.DataOutputStream(new java.io.BufferedOutputStream(java.nio.file.Files.newOutputStream(folder.resolve("java-particle-holes-depth.bin"))))) {
                for(int mode=0;mode<4;mode++) {
                    int w=9,h=9;ij.process.ImageProcessor ip;
                    if(mode<2) {
                        short[] pixels=new short[w*h];java.util.Arrays.fill(pixels,(short)(mode==0?7:200));
                        for(int y=2;y<7;y++)for(int x=2;x<7;x++)if(x==2||x==6||y==2||y==6)pixels[x+y*w]=(short)(mode==0?300:0);
                        ip=new ShortProcessor(w,h,pixels,null);
                    } else {
                        float[] pixels=new float[w*h];java.util.Arrays.fill(pixels,7f);
                        for(int y=2;y<7;y++)for(int x=2;x<7;x++)if(x==2||x==6||y==2||y==6)pixels[x+y*w]=200;
                        if(mode==3)pixels[4+4*w]=Float.NaN;
                        ip=new FloatProcessor(w,h,pixels);
                    }
                    ip.setThreshold(mode==1?0:100,mode==1?100:65535,ij.process.ImageProcessor.NO_LUT_UPDATE);
                    ImagePlus imp=new ImagePlus("holes",ip);ij.measure.ResultsTable rt=new ij.measure.ResultsTable();
                    int options=ij.plugin.filter.ParticleAnalyzer.INCLUDE_HOLES|ij.plugin.filter.ParticleAnalyzer.SHOW_ROI_MASKS;
                    int measurements=Measurements.AREA|Measurements.MEAN|Measurements.STD_DEV|Measurements.CENTROID|Measurements.PERIMETER;
                    ij.plugin.filter.ParticleAnalyzer analyzer=new ij.plugin.filter.ParticleAnalyzer(options,measurements,rt,0,Double.POSITIVE_INFINITY);
                    analyzer.setHideOutputImage(true);if(!analyzer.analyze(imp))throw new AssertionError("ParticleAnalyzer failed");
                    out.writeInt(rt.size());for(int i=0;i<rt.size();i++)for(String name:new String[]{"Area","Mean","StdDev","X","Y","Perim."})out.writeDouble(rt.getValue(name,i));
                    ij.process.ImageProcessor result=analyzer.getOutputImage().getProcessor();for(int i=0;i<w*h;i++)out.writeShort(result.get(i));
                }
            } catch(Exception e) {throw new RuntimeException(e);}
            return;
        }
        if (args[0].equals("particle_holes_generate")) {
            try (java.io.DataOutputStream out=new java.io.DataOutputStream(new java.io.BufferedOutputStream(java.nio.file.Files.newOutputStream(folder.resolve("java-particle-holes.bin"))))) {
                java.util.Random rng=new java.util.Random(7451);
                for(int sample=0;sample<60;sample++) {
                    int w=20+rng.nextInt(35),h=20+rng.nextInt(30);byte[] pixels=new byte[w*h];
                    for(int c=0;c<10;c++) {
                        int cx=rng.nextInt(w),cy=rng.nextInt(h),rx=1+rng.nextInt(9),ry=1+rng.nextInt(9);boolean erase=rng.nextInt(4)==0;
                        for(int y=0;y<h;y++)for(int x=0;x<w;x++)if((x-cx)*(x-cx)/(double)(rx*rx)+(y-cy)*(y-cy)/(double)(ry*ry)<=1)pixels[x+y*w]=(byte)(erase?20:200);
                    }
                    out.writeInt(w);out.writeInt(h);out.write(pixels);
                    for(int roiType=0;roiType<3;roiType++) {
                        ByteProcessor ip=new ByteProcessor(w,h,pixels.clone(),null);ip.setThreshold(100,255,ij.process.ImageProcessor.NO_LUT_UPDATE);
                        ImagePlus imp=new ImagePlus("holes",ip);
                        if(roiType==1)imp.setRoi(new Roi(2,2,w-4,h-4));
                        if(roiType==2)imp.setRoi(new OvalRoi(2,2,w-4,h-4));
                        ip.setRoi(imp.getRoi());
                        ij.measure.ResultsTable rt=new ij.measure.ResultsTable();
                        int options=ij.plugin.filter.ParticleAnalyzer.INCLUDE_HOLES|ij.plugin.filter.ParticleAnalyzer.SHOW_ROI_MASKS;
                        ij.plugin.filter.ParticleAnalyzer analyzer=new ij.plugin.filter.ParticleAnalyzer(options,Measurements.AREA|Measurements.MEAN|Measurements.PERIMETER,rt,0,Double.POSITIVE_INFINITY);
                        analyzer.setHideOutputImage(true);
                        if(!analyzer.analyze(imp,ip))throw new AssertionError("ParticleAnalyzer failed");
                        out.writeInt(rt.size());
                        for(int i=0;i<rt.size();i++){out.writeDouble(rt.getValue("Area",i));out.writeDouble(rt.getValue("Mean",i));out.writeDouble(rt.getValue("Perim.",i));}
                        ij.process.ImageProcessor result=analyzer.getOutputImage().getProcessor();
                        for(int i=0;i<w*h;i++)out.writeShort(result.get(i));
                    }
                }
            } catch(Exception e) {throw new RuntimeException(e);}
            return;
        }
        if (args[0].equals("oval_mask_generate")) {
            try (java.io.DataOutputStream out=new java.io.DataOutputStream(new java.io.BufferedOutputStream(java.nio.file.Files.newOutputStream(folder.resolve("java-oval-masks.bin"))))) {
                for(int w=1;w<=30;w++)for(int h=1;h<=30;h++) {
                    ij.process.ImageProcessor mask=new OvalRoi(0,0,w,h).getMask();
                    out.write((byte[])mask.getPixels());
                }
            } catch(Exception e) {throw new RuntimeException(e);}
            return;
        }
        if (args[0].equals("particle_summary_generate")) {
            try (java.io.DataOutputStream out=new java.io.DataOutputStream(new java.io.BufferedOutputStream(java.nio.file.Files.newOutputStream(folder.resolve("java-particle-summary.bin"))))) {
                for(int region=0;region<3;region++)for(boolean empty:new boolean[]{false,true}) {
                    int w=20,h=16;byte[] p=new byte[w*h];
                    if(!empty) {
                        for(int y=2;y<5;y++)for(int x=2;x<6;x++)p[x+y*w]=(byte)(110+x+y);
                        for(int y=6;y<11;y++)for(int x=8;x<13;x++)p[x+y*w]=(byte)(120+x+y);
                        for(int y=11;y<14;y++)for(int x=15;x<18;x++)p[x+y*w]=(byte)(130+x+y);
                    }
                    ByteProcessor ip=new ByteProcessor(w,h,p,null);ip.setThreshold(100,255,ij.process.ImageProcessor.NO_LUT_UPDATE);
                    ImagePlus imp=new ImagePlus("summary",ip);Calibration cal=imp.getCalibration();cal.pixelWidth=0.7;cal.pixelHeight=0.4;cal.setUnit("um");
                    if(region==1)imp.setRoi(new Roi(1,1,14,12));
                    if(region==2)imp.setRoi(new OvalRoi(1,1,14,12));
                    ip.setRoi(imp.getRoi());
                    ij.measure.ResultsTable rt=new ij.measure.ResultsTable(),summary=new ij.measure.ResultsTable();
                    ij.plugin.filter.ParticleAnalyzer.setSummaryTable(summary);
                    int measurements=Measurements.AREA|Measurements.MEAN|Measurements.PERIMETER|Measurements.SHAPE_DESCRIPTORS|Measurements.INTEGRATED_DENSITY|Measurements.MEDIAN|Measurements.MODE|Measurements.SKEWNESS|Measurements.KURTOSIS|Measurements.FERET|Measurements.ELLIPSE;
                    ij.plugin.filter.ParticleAnalyzer analyzer=new ij.plugin.filter.ParticleAnalyzer(ij.plugin.filter.ParticleAnalyzer.DISPLAY_SUMMARY,measurements,rt,0,Double.POSITIVE_INFINITY);
                    if(!analyzer.analyze(imp,ip))throw new AssertionError("ParticleAnalyzer failed");
                    for(String name:new String[]{"Count","Total Area","Average Size","%Area","Mean","Perim.","Circ.","IntDen","Median","Mode","Skew","Kurt","Solidity","Feret","FeretX","FeretY","FeretAngle","MinFeret","Major","Minor","Angle"})out.writeDouble(summary.getValue(name,0));
                }
            } catch(Exception e) {throw new RuntimeException(e);}
            return;
        }
        if (args[0].equals("particle_mask_generate")) {
            try (java.io.DataOutputStream out=new java.io.DataOutputStream(new java.io.BufferedOutputStream(java.nio.file.Files.newOutputStream(folder.resolve("java-particle-mask.bin"))))) {
                java.util.Random rng=new java.util.Random(30017);
                for(int sample=0;sample<36;sample++) {
                    int w=24+rng.nextInt(30),h=24+rng.nextInt(30);byte[] pixels=new byte[w*h];
                    for(int c=0;c<9;c++) {
                        int cx=rng.nextInt(w),cy=rng.nextInt(h),rx=1+rng.nextInt(7),ry=1+rng.nextInt(7);boolean erase=rng.nextInt(5)==0;
                        for(int y=0;y<h;y++)for(int x=0;x<w;x++)if((x-cx)*(x-cx)/(double)(rx*rx)+(y-cy)*(y-cy)/(double)(ry*ry)<=1)pixels[x+y*w]=(byte)(erase?0:255);
                    }
                    out.writeInt(w);out.writeInt(h);out.write(pixels);
                    for(boolean numbered:new boolean[]{false,true}) {
                        ByteProcessor ip=new ByteProcessor(w,h,pixels.clone(),null);ip.setThreshold(255,255,ij.process.ImageProcessor.NO_LUT_UPDATE);
                        ImagePlus imp=new ImagePlus("shapes",ip);ij.measure.ResultsTable rt=new ij.measure.ResultsTable();
                        int options=numbered?ij.plugin.filter.ParticleAnalyzer.SHOW_ROI_MASKS:ij.plugin.filter.ParticleAnalyzer.SHOW_MASKS;
                        ij.plugin.filter.ParticleAnalyzer analyzer=new ij.plugin.filter.ParticleAnalyzer(options,Measurements.AREA|Measurements.PERIMETER,rt,3,120,0.2,1.0);
                        analyzer.setHideOutputImage(true);
                        if(!analyzer.analyze(imp))throw new AssertionError("ParticleAnalyzer failed");
                        ij.process.ImageProcessor result=analyzer.getOutputImage().getProcessor();
                        for(int i=0;i<w*h;i++)out.writeShort(numbered?result.get(i):result.get(i));
                    }
                }
            } catch(Exception e) {throw new RuntimeException(e);}
            return;
        }
        if (args[0].equals("particle_circularity_generate")) {
            try (java.io.DataOutputStream out=new java.io.DataOutputStream(new java.io.BufferedOutputStream(java.nio.file.Files.newOutputStream(folder.resolve("java-particle-circularity.bin"))))) {
                double[][] ranges={{0,1},{0,0.5},{0.5,0.8},{0.8,1},{1,1},{1,2},{0,2}};
                int w=50,h=28; byte[] pixels=new byte[w*h];
                pixels[2+2*w]=(byte)255;
                for(int x=7;x<15;x++)pixels[x+2*w]=(byte)255;
                for(int y=2;y<7;y++)for(int x=19;x<24;x++)pixels[x+y*w]=(byte)255;
                for(int y=2;y<5;y++)for(int x=28;x<40;x++)pixels[x+y*w]=(byte)255;
                for(int y=12;y<25;y++)for(int x=4;x<19;x++)if((x-11)*(x-11)/49.0+(y-18)*(y-18)/36.0<=1)pixels[x+y*w]=(byte)255;
                for(boolean calibrated:new boolean[]{false,true})for(double[] range:ranges) {
                    ByteProcessor ip=new ByteProcessor(w,h,pixels.clone(),null);ip.setThreshold(255,255,ij.process.ImageProcessor.NO_LUT_UPDATE);
                    ImagePlus imp=new ImagePlus("shapes",ip);
                    if(calibrated){Calibration cal=imp.getCalibration();cal.pixelWidth=0.5;cal.pixelHeight=0.25;cal.setUnit("um");}
                    ij.measure.ResultsTable rt=new ij.measure.ResultsTable();
                    ij.plugin.filter.ParticleAnalyzer analyzer=new ij.plugin.filter.ParticleAnalyzer(0,Measurements.AREA|Measurements.PERIMETER|Measurements.SHAPE_DESCRIPTORS,rt,0,Double.POSITIVE_INFINITY,range[0],range[1]);
                    if(!analyzer.analyze(imp))throw new AssertionError("ParticleAnalyzer failed");
                    out.writeInt(rt.size());for(int i=0;i<rt.size();i++){out.writeDouble(rt.getValue("Area",i));out.writeDouble(rt.getValue("Circ.",i));}
                }
            } catch(Exception e) {throw new RuntimeException(e);}
            return;
        }
        if (args[0].equals("particle_shape_generate")) {
            try (java.io.DataOutputStream out=new java.io.DataOutputStream(new java.io.BufferedOutputStream(java.nio.file.Files.newOutputStream(folder.resolve("java-particle-shape.bin"))))) {
                java.util.Random rng=new java.util.Random(2967);
                for(int sample=0;sample<80;sample++) {
                    int w=12+rng.nextInt(45),h=12+rng.nextInt(40);byte[] pixels=new byte[w*h];
                    int count=1+rng.nextInt(8);
                    for(int c=0;c<count;c++) {
                        int cx=rng.nextInt(w),cy=rng.nextInt(h),rx=1+rng.nextInt(8),ry=1+rng.nextInt(8);
                        boolean erase=rng.nextInt(8)==0;
                        for(int y=0;y<h;y++)for(int x=0;x<w;x++) {
                            double dx=(x-cx)/(double)rx,dy=(y-cy)/(double)ry;
                            if(dx*dx+dy*dy<=1)pixels[y*w+x]=(byte)(erase?0:255);
                        }
                    }
                    out.writeInt(w);out.writeInt(h);out.write(pixels);
                    for(boolean calibrated:new boolean[]{false,true}) {
                        ByteProcessor ip=new ByteProcessor(w,h,pixels.clone(),null);ip.setThreshold(255,255,ij.process.ImageProcessor.NO_LUT_UPDATE);
                        ImagePlus imp=new ImagePlus("shapes",ip);
                        if(calibrated){Calibration cal=imp.getCalibration();cal.pixelWidth=0.5;cal.pixelHeight=0.25;cal.setUnit("um");}
                        ij.measure.ResultsTable rt=new ij.measure.ResultsTable();
                        int measurements=Measurements.AREA|Measurements.PERIMETER|Measurements.SHAPE_DESCRIPTORS;
                        ij.plugin.filter.ParticleAnalyzer analyzer=new ij.plugin.filter.ParticleAnalyzer(0,measurements,rt,0,Double.POSITIVE_INFINITY);
                        if(!analyzer.analyze(imp))throw new AssertionError("ParticleAnalyzer failed");
                        out.writeInt(rt.size());
                        for(int i=0;i<rt.size();i++) {out.writeDouble(rt.getValue("Area",i));out.writeDouble(rt.getValue("Perim.",i));out.writeDouble(rt.getValue("Circ.",i));}
                    }
                }
            } catch(Exception e) {throw new RuntimeException(e);}
            return;
        }
        if (args[0].equals("particle_area_generate")) {
            try (java.io.DataOutputStream out=new java.io.DataOutputStream(new java.io.BufferedOutputStream(java.nio.file.Files.newOutputStream(folder.resolve("java-particle-area.bin"))))) {
                double[][] ranges={{0,Double.POSITIVE_INFINITY},{2,4},{4,6},{2.5,5.5},{6,6},{0.5,1.5}};
                for(double[] range:ranges) {
                    int w=12,h=8;byte[] p=new byte[w*h];
                    p[1+w]= (byte)255;
                    for(int x=4;x<=5;x++)p[x+w]=(byte)255;
                    for(int y=1;y<=2;y++)for(int x=8;x<=9;x++)p[x+y*w]=(byte)255;
                    for(int y=5;y<=6;y++)for(int x=4;x<=6;x++)p[x+y*w]=(byte)255;
                    ByteProcessor ip=new ByteProcessor(w,h,p,null);ip.setThreshold(255,255,ij.process.ImageProcessor.NO_LUT_UPDATE);
                    ImagePlus imp=new ImagePlus("particles",ip);
                    Calibration cal=imp.getCalibration();cal.pixelWidth=0.5;cal.pixelHeight=0.25;cal.setUnit("um");
                    ij.measure.ResultsTable rt=new ij.measure.ResultsTable();
                    ij.plugin.filter.ParticleAnalyzer analyzer=new ij.plugin.filter.ParticleAnalyzer(0,Measurements.AREA,rt,range[0],range[1]);
                    if(!analyzer.analyze(imp))throw new AssertionError("ParticleAnalyzer failed");
                    out.writeInt(rt.size());for(int i=0;i<rt.size();i++)out.writeDouble(rt.getValue("Area",i));
                }
            } catch(Exception e) {throw new RuntimeException(e);}
            return;
        }
        if (args[0].equals("outline_generate")) {
            try (java.io.DataOutputStream out=new java.io.DataOutputStream(new java.io.BufferedOutputStream(java.nio.file.Files.newOutputStream(folder.resolve("java-outline.bin"))))) {
                for(int[] dim:new int[][]{{1,1},{1,7},{2,2},{5,5},{12,9}})
                    for(int pattern=0;pattern<4;pattern++)for(int background:new int[]{0,255})for(boolean selected:new boolean[]{false,true}) {
                        int w=dim[0],h=dim[1];byte[] pixels=new byte[w*h];
                        for(int i=0;i<pixels.length;i++) {
                            int x=i%w,y=i/w;
                            boolean fg=pattern==0 || pattern==1 && (x+y)%3==0 || pattern==2 && x>0 && y>0 && x<w-1 && y<h-1 || pattern==3 && ((x*3+y*5+x*y)%11<7);
                            pixels[i]=(byte)(fg?255-background:background);
                        }
                        ByteProcessor ip=new ByteProcessor(w,h,pixels,null);
                        if(background==0)ip.invertLut();
                        if(selected)ip.setRoi(w/4,h/4,Math.max(1,w/2),Math.max(1,h/2));
                        // BinaryProcessor.outline can index out of bounds on tiny
                        // images. Preserve those pixels in our reference.
                        if(w>=3 && h>=3)ip.outline();
                        out.write((byte[])ip.getPixels());
                    }
            } catch(Exception e) {throw new RuntimeException(e);}
            return;
        }
        if (args[0].equals("voronoi_generate")) {
            try (java.io.DataOutputStream out=new java.io.DataOutputStream(new java.io.BufferedOutputStream(java.nio.file.Files.newOutputStream(folder.resolve("java-voronoi.bin"))))) {
                java.util.Random rng=new java.util.Random(6420);
                for(int sample=0;sample<60;sample++) {
                    int w=15+rng.nextInt(60),h=15+rng.nextInt(55),background=sample%2==0?0:255;
                    int count=sample%10==0?0:1+rng.nextInt(9);byte[] pixels=new byte[w*h];
                    java.util.Arrays.fill(pixels,(byte)background);
                    for(int c=0;c<count;c++) {
                        int cx=rng.nextInt(w),cy=rng.nextInt(h),rx=1+rng.nextInt(10),ry=1+rng.nextInt(10);
                        boolean erase=rng.nextInt(7)==0;
                        for(int y=0;y<h;y++)for(int x=0;x<w;x++) {
                            double dx=(x-cx)/(double)rx,dy=(y-cy)/(double)ry;
                            if(dx*dx+dy*dy<=1.0)pixels[y*w+x]=(byte)(erase?background:255-background);
                        }
                    }
                    out.writeInt(w);out.writeInt(h);out.writeInt(background);out.write(pixels);
                    ByteProcessor src=new ByteProcessor(w,h,pixels,null);
                    FloatProcessor edm=new ij.plugin.filter.EDM().makeFloatEDM(src,(byte)(255-background),false);
                    edm.multiply(-1);
                    ByteProcessor mask=new ij.plugin.filter.MaximumFinder().findMaxima(edm,0.5,ij.process.ImageProcessor.NO_THRESHOLD,ij.plugin.filter.MaximumFinder.SEGMENTED,false,false);
                    edm.multiply(-1);
                    byte[] m=(byte[])mask.getPixels();float[] p=(float[])edm.getPixels();
                    for(int i=0;i<p.length;i++)out.writeFloat(m[i]==(byte)255?0:p[i]);
                }
            } catch(Exception e) {throw new RuntimeException(e);}
            return;
        }
        if (args[0].equals("watershed_shapes_generate")) {
            try (java.io.DataOutputStream out=new java.io.DataOutputStream(new java.io.BufferedOutputStream(java.nio.file.Files.newOutputStream(folder.resolve("java-watershed-shapes.bin"))))) {
                java.util.Random rng=new java.util.Random(8592);
                for(int sample=0;sample<80;sample++) {
                    int w=25+rng.nextInt(72),h=25+rng.nextInt(64);
                    int count=2+rng.nextInt(12);byte[] pixels=new byte[w*h];
                    for(int c=0;c<count;c++) {
                        int cx=rng.nextInt(w),cy=rng.nextInt(h);
                        int rx=2+rng.nextInt(15),ry=2+rng.nextInt(15);
                        boolean erase=rng.nextInt(6)==0;
                        for(int y=0;y<h;y++)for(int x=0;x<w;x++) {
                            double dx=(x-cx)/(double)rx,dy=(y-cy)/(double)ry;
                            if(dx*dx+dy*dy<=1.0)pixels[y*w+x]=(byte)(erase?0:255);
                        }
                    }
                    out.writeInt(w);out.writeInt(h);out.write(pixels);
                    ByteProcessor ip=new ByteProcessor(w,h,pixels.clone(),null);
                    new ij.plugin.filter.EDM().toWatershed(ip);
                    out.write((byte[])ip.getPixels());
                }
            } catch(Exception e) {throw new RuntimeException(e);}
            return;
        }
        if (args[0].equals("watershed_generate")) {
            try (java.io.DataOutputStream out=new java.io.DataOutputStream(new java.io.BufferedOutputStream(java.nio.file.Files.newOutputStream(folder.resolve("java-watershed.bin"))))) {
                for(int[] dim:new int[][]{{1,1},{1,8},{9,7},{30,25},{80,63}})for(int pattern=0;pattern<8;pattern++)for(int background:new int[]{0,255}) {
                    int w=dim[0],h=dim[1];byte[] p=new byte[w*h];
                    for(int i=0;i<p.length;i++) {
                        int x=i%w,y=i/w,dx=x-w/3,dx2=x-2*w/3,dy=y-h/2,r=Math.min(w,h)/4;
                        boolean foreground=pattern==0 || pattern==1 && (x+y)%3==0 ||
                            pattern==2 && (x<2 || y<2 || x>w-4 || y>h-4) ||
                            pattern==3 && ((x*19+y*47+x*y*7)%101<13) ||
                            pattern==4 && (dx*dx+dy*dy<r*r || dx2*dx2+dy*dy<r*r) ||
                            pattern==5 && (x>1 && y>1 && x<w-2 && y<h-2) ||
                            pattern==6 && (dx*dx+dy*dy<r*r || dx2*dx2+dy*dy<(r*3/4)*(r*3/4)) ||
                            pattern==7 && ((x*7+y*13+x*y*3)%19<12);
                        p[i]=(byte)(foreground?255:0);
                    }
                    ByteProcessor src=new ByteProcessor(w,h,p,null);
                    new ij.plugin.filter.EDM().toWatershed(src);
                    for(byte v:(byte[])src.getPixels())out.writeByte(background==0?v:255-(v&255));
                }
            } catch(Exception e) {throw new RuntimeException(e);}
            return;
        }
        if (args[0].equals("uep_generate")) {
            try (java.io.DataOutputStream out=new java.io.DataOutputStream(new java.io.BufferedOutputStream(java.nio.file.Files.newOutputStream(folder.resolve("java-uep.bin"))))) {
                for(int[] dim:new int[][]{{1,1},{1,8},{9,7},{30,25},{80,63}})for(int pattern=0;pattern<6;pattern++)for(int background:new int[]{0,255}) {
                    int w=dim[0],h=dim[1];byte[] p=new byte[w*h];
                    for(int i=0;i<p.length;i++) {
                        int x=i%w,y=i/w,dx=x-w/3,dx2=x-2*w/3,dy=y-h/2,r=Math.min(w,h)/4;
                        boolean foreground=pattern==0 || pattern==1 && (x+y)%3==0 ||
                            pattern==2 && (x<2 || y<2 || x>w-4 || y>h-4) ||
                            pattern==3 && ((x*19+y*47+x*y*7)%101<13) ||
                            pattern==4 && (dx*dx+dy*dy<r*r || dx2*dx2+dy*dy<r*r) ||
                            pattern==5 && (x>1 && y>1 && x<w-2 && y<h-2);
                        p[i]=(byte)(foreground?255-background:background);
                    }
                    ByteProcessor src=new ByteProcessor(w,h,p,null);
                    FloatProcessor edm=new ij.plugin.filter.EDM().makeFloatEDM(src,(byte)background,false);
                    ByteProcessor maxima=new ij.plugin.filter.MaximumFinder().findMaxima(edm,0.5,ij.process.ImageProcessor.NO_THRESHOLD,ij.plugin.filter.MaximumFinder.SINGLE_POINTS,false,true);
                    byte[] mask=(byte[])maxima.getPixels();float[] distances=(float[])edm.getPixels();
                    for(int i=0;i<mask.length;i++)out.writeFloat(mask[i]!=0?distances[i]:0);
                }
            } catch(Exception e) {throw new RuntimeException(e);}
            return;
        }
        if (args[0].equals("edm_generate")) {
            try (java.io.DataOutputStream out=new java.io.DataOutputStream(new java.io.BufferedOutputStream(java.nio.file.Files.newOutputStream(folder.resolve("java-edm.bin"))))) {
                for(int[] dim:new int[][]{{1,1},{1,8},{8,1},{9,7},{80,63}})for(int pattern=0;pattern<4;pattern++)
                  for(int background:new int[]{0,255})for(boolean edge:new boolean[]{false,true}) {
                    int w=dim[0],h=dim[1];byte[] p=new byte[w*h];
                    for(int i=0;i<p.length;i++) {
                        int x=i%w,y=i/w;
                        boolean white=pattern==0 || pattern==1 && (x+y)%3==0 || pattern==2 && (x<2 || y<2 || x>w-4 || y>h-4) || pattern==3 && ((x*19+y*47+x*y*7)%101<13);
                        p[i]=(byte)(white?255:0);
                    }
                    ByteProcessor src=new ByteProcessor(w,h,p,null);
                    FloatProcessor result=new ij.plugin.filter.EDM().makeFloatEDM(src,(byte)background,edge);
                    for(float v:(float[])result.getPixels())out.writeFloat(v);
                }
            } catch(Exception e) {throw new RuntimeException(e);}
            return;
        }
        if (args[0].equals("rotate_fill_generate")) {
            try (java.io.DataOutputStream out=new java.io.DataOutputStream(new java.io.BufferedOutputStream(java.nio.file.Files.newOutputStream(folder.resolve("java-rotate-fill.bin"))))) {
                final int w=8,h=6;
                for(int type:new int[]{8,16,32,24})for(int method=0;method<3;method++)for(double angle:new double[]{-37,15,90}) {
                    ij.process.ImageProcessor ip;
                    if(type==8){byte[] p=new byte[w*h];for(int i=0;i<p.length;i++)p[i]=(byte)((i*37+(i/w)*13)%256);ip=new ByteProcessor(w,h,p,null);ip.setBackgroundValue(90);}
                    else if(type==16){short[] p=new short[w*h];for(int i=0;i<p.length;i++)p[i]=(short)(((i*37+(i/w)*13)%256)*201);ip=new ShortProcessor(w,h,p,null);ip.setBackgroundValue(12345);}
                    else if(type==32){float[] p=new float[w*h];for(int i=0;i<p.length;i++)p[i]=((i*37+(i/w)*13)%256)/13.0f-3.0f;ip=new FloatProcessor(w,h,p);ip.setBackgroundValue(12.5);}
                    else {int[] p=new int[w*h];for(int i=0;i<p.length;i++){int v=(i*37+(i/w)*13)%256;p[i]=0xff000000|(v<<16)|(((v*3+5)%256)<<8)|((255-v*7%256)&255);}ip=new ColorProcessor(w,h,p);ip.setBackgroundColor(new java.awt.Color(10,20,30));}
                    ip.setInterpolationMethod(method);ip.rotate(angle);
                    for(int i=0;i<w*h;i++) {
                        if(type==24){int v=ip.get(i);out.writeFloat((v>>16)&255);out.writeFloat((v>>8)&255);out.writeFloat(v&255);}
                        else out.writeFloat(ip.getf(i));
                    }
                }
            } catch(Exception e) {throw new RuntimeException(e);}
            return;
        }
        if (args[0].equals("rotate_enlarge_generate")) {
            try (java.io.DataOutputStream out=new java.io.DataOutputStream(new java.io.BufferedOutputStream(java.nio.file.Files.newOutputStream(folder.resolve("java-rotate-enlarge.bin"))))) {
                int[][] dims={{5,7},{8,6},{11,13},{20,20}};
                double[] angles={-37,0,15,45,90,135};
                for(int[] dim:dims) for(double angle:angles) {
                    int w=dim[0],h=dim[1];
                    Roi rotated=ij.plugin.RoiRotator.rotate(new Roi(0,0,w,h),angle);
                    java.awt.geom.Rectangle2D.Double bounds=rotated.getFloatBounds();
                    int newW=Math.max(w,(int)Math.round(bounds.width));
                    int newH=Math.max(h,(int)Math.round(bounds.height));
                    out.writeInt(newW);out.writeInt(newH);
                    byte[] values=new byte[w*h];for(int i=0;i<values.length;i++)values[i]=(byte)((i*37+(i/w)*13)%256);
                    ByteProcessor source=new ByteProcessor(w,h,values,null);
                    ByteProcessor padded=new ByteProcessor(newW,newH);
                    padded.insert(source,(newW-w)/2,(newH-h)/2);
                    padded.setBackgroundValue(0);padded.setInterpolationMethod(ij.process.ImageProcessor.NONE);padded.rotate(angle);
                    out.write((byte[])padded.getPixels());
                }
            } catch(Exception e) {throw new RuntimeException(e);}
            return;
        }
        if (args[0].equals("rotate_generate")) {
            try (java.io.DataOutputStream out=new java.io.DataOutputStream(new java.io.BufferedOutputStream(java.nio.file.Files.newOutputStream(folder.resolve("java-rotate.bin"))))) {
                for(int type:new int[]{8,16,32,24})for(int[] dim:new int[][]{{5,7},{8,6}})for(int method=0;method<3;method++)for(double angle:new double[]{-37,0,15,90}) {
                    int w=dim[0],h=dim[1];ij.process.ImageProcessor ip;
                    if(type==8){byte[] p=new byte[w*h];for(int i=0;i<p.length;i++)p[i]=(byte)((i*37+(i/w)*13)%256);ip=new ByteProcessor(w,h,p,null);}
                    else if(type==16){short[] p=new short[w*h];for(int i=0;i<p.length;i++)p[i]=(short)(((i*37+(i/w)*13)%256)*201);ip=new ShortProcessor(w,h,p,null);}
                    else if(type==32){float[] p=new float[w*h];for(int i=0;i<p.length;i++)p[i]=((i*37+(i/w)*13)%256)/13.0f-3.0f;ip=new FloatProcessor(w,h,p);}
                    else {int[] p=new int[w*h];for(int i=0;i<p.length;i++){int v=(i*37+(i/w)*13)%256;p[i]=0xff000000|(v<<16)|(((v*3+5)%256)<<8)|((255-v*7%256)&255);}ip=new ColorProcessor(w,h,p);}
                    ip.setBackgroundValue(0);ip.setInterpolationMethod(method);ip.rotate(angle);
                    for(int i=0;i<w*h;i++) {
                        if(type==24){int v=ip.get(i);out.writeFloat((v>>16)&255);out.writeFloat((v>>8)&255);out.writeFloat(v&255);}
                        else out.writeFloat(ip.getf(i));
                    }
                }
            } catch (Exception e) { throw new RuntimeException(e); }
            return;
        }
        if (args[0].equals("edges_generate") || args[0].equals("sharpen_generate")) {
            boolean sharpen = args[0].equals("sharpen_generate");
            try (java.io.DataOutputStream out=new java.io.DataOutputStream(new java.io.BufferedOutputStream(java.nio.file.Files.newOutputStream(folder.resolve(sharpen ? "java-sharpen.bin" : "java-edges.bin"))))) {
                for(int type:new int[]{8,16,32,24})for(int[] dim:new int[][]{{1,1},{1,5},{2,1},{2,2},{9,7}}) {
                    int w=dim[0],h=dim[1];ij.process.ImageProcessor ip;
                    if(type==8){byte[] p=new byte[w*h];for(int i=0;i<p.length;i++)p[i]=(byte)((i*37+(i/w)*13)%256);ip=new ByteProcessor(w,h,p,null);}
                    else if(type==16){short[] p=new short[w*h];for(int i=0;i<p.length;i++)p[i]=(short)(((i*37+(i/w)*13)%256)*201);ip=new ShortProcessor(w,h,p,null);}
                    else if(type==32){float[] p=new float[w*h];for(int i=0;i<p.length;i++)p[i]=((i*37+(i/w)*13)%256)/13.0f-3.0f;ip=new FloatProcessor(w,h,p);}
                    else {int[] p=new int[w*h];for(int i=0;i<p.length;i++){int v=(i*37+(i/w)*13)%256;p[i]=0xff000000|(v<<16)|(((v*3+5)%256)<<8)|((255-v*7%256)&255);}ip=new ColorProcessor(w,h,p);}
                    if (sharpen) ip.sharpen(); else ip.findEdges();
                    for(int i=0;i<w*h;i++) {
                        if(type==24){int v=ip.get(i);out.writeFloat((v>>16)&255);out.writeFloat((v>>8)&255);out.writeFloat(v&255);}
                        else out.writeFloat(ip.getf(i));
                    }
                }
            } catch (Exception e) { throw new RuntimeException(e); }
            return;
        }
        if (args[0].equals("convolve_generate")) {
            try (java.io.DataOutputStream out=new java.io.DataOutputStream(new java.io.BufferedOutputStream(java.nio.file.Files.newOutputStream(folder.resolve("java-convolve.bin"))))) {
                final int w=9,h=7;
                float[][] kernels={{1,2,1,2,4,2,1,2,1},{-1,0,1},{0.2f,-0.3f,0.7f,1.2f,0.3f}};
                int[][] sizes={{3,3},{3,1},{1,5}};
                for(int type:new int[]{8,16,32,24})for(int k=0;k<kernels.length;k++)for(boolean normalize:new boolean[]{false,true}) {
                    int channels=type==24?3:1;
                    ij.process.ImageProcessor[] ips=new ij.process.ImageProcessor[channels];
                    for(int c=0;c<channels;c++) {
                        if(type==8 || type==24){byte[] p=new byte[w*h];for(int i=0;i<p.length;i++)p[i]=(byte)((i*37+(i/w)*13+c*61)%256);ips[c]=new ByteProcessor(w,h,p,null);}
                        else if(type==16){short[] p=new short[w*h];for(int i=0;i<p.length;i++)p[i]=(short)(((i*37+(i/w)*13)%256)*201);ips[c]=new ShortProcessor(w,h,p,null);}
                        else {float[] p=new float[w*h];for(int i=0;i<p.length;i++)p[i]=((i*37+(i/w)*13)%256)/13.0f-3.0f;ips[c]=new FloatProcessor(w,h,p);}
                        ij.plugin.filter.Convolver conv=new ij.plugin.filter.Convolver();conv.setNormalize(normalize);
                        conv.convolve(ips[c],kernels[k],sizes[k][0],sizes[k][1]);
                    }
                    for(int i=0;i<w*h;i++)for(int c=0;c<channels;c++)out.writeFloat(ips[c].getf(i));
                }
            } catch (Exception e) { throw new RuntimeException(e); }
            return;
        }
        if (args[0].equals("bandpass_image_generate")) {
            try (java.io.DataOutputStream out=new java.io.DataOutputStream(new java.io.BufferedOutputStream(java.nio.file.Files.newOutputStream(folder.resolve("java-bandpass-image.bin"))))) {
                Class<?> c=ij.plugin.filter.FFTFilter.class;
                java.lang.reflect.Method filter=c.getDeclaredMethod("filter",ij.process.ImageProcessor.class);filter.setAccessible(true);
                java.lang.reflect.Field impField=c.getDeclaredField("imp");impField.setAccessible(true);
                String[] fields={"filterLargeDia","filterSmallDia","choiceIndex","toleranceDia","doScalingDia","saturateDia"};
                java.lang.reflect.Field[] f=new java.lang.reflect.Field[fields.length];
                for(int i=0;i<f.length;i++){f[i]=c.getDeclaredField(fields[i]);f[i].setAccessible(true);}
                final int w=17,h=13;
                for(int type:new int[]{8,16,32,24})for(int direction=0;direction<3;direction++)for(boolean scaling:new boolean[]{false,true})for(boolean saturate:new boolean[]{false,true}) {
                    ij.process.ImageProcessor ip;
                    if(type==8){byte[] p=new byte[w*h];for(int i=0;i<p.length;i++)p[i]=(byte)((i*37+(i/w)*13)%256);ip=new ByteProcessor(w,h,p,null);}
                    else if(type==16){short[] p=new short[w*h];for(int i=0;i<p.length;i++)p[i]=(short)(((i*37+(i/w)*13)%256)*201);ip=new ShortProcessor(w,h,p,null);}
                    else if(type==32){float[] p=new float[w*h];for(int i=0;i<p.length;i++)p[i]=((i*37+(i/w)*13)%256)/13.0f-3.0f;ip=new FloatProcessor(w,h,p);}
                    else {int[] p=new int[w*h];for(int i=0;i<p.length;i++){int v=(i*37+(i/w)*13)%256;p[i]=0xff000000|(v<<16)|(((v*3+5)%256)<<8)|((255-v*7%256)&255);}ip=new ColorProcessor(w,h,p);}
                    ij.plugin.filter.FFTFilter fft=new ij.plugin.filter.FFTFilter();
                    impField.set(fft,new ImagePlus("src",ip));
                    f[0].setDouble(null,40);f[1].setDouble(null,3);f[2].setInt(null,direction);
                    f[3].setDouble(null,5);f[4].setBoolean(null,scaling);f[5].setBoolean(null,saturate);
                    filter.invoke(fft,ip);
                    for(int i=0;i<w*h;i++) {
                        if(type==24){int v=ip.get(i);out.writeFloat((v>>16)&255);out.writeFloat((v>>8)&255);out.writeFloat(v&255);}
                        else out.writeFloat(ip.getf(i));
                    }
                }
            } catch (Exception e) { throw new RuntimeException(e); }
            return;
        }
        if (args[0].equals("bandpass_generate")) {
            try (java.io.DataOutputStream out=new java.io.DataOutputStream(new java.io.BufferedOutputStream(java.nio.file.Files.newOutputStream(folder.resolve("java-bandpass.bin"))))) {
                java.lang.reflect.Method filter=ij.plugin.filter.FFTFilter.class.getDeclaredMethod("filterLargeSmall",ij.process.ImageProcessor.class,double.class,double.class,int.class,double.class);
                filter.setAccessible(true);
                for(int[] dim:new int[][]{{3,5},{8,8},{10,6},{17,9}}) for(int direction=0;direction<3;direction++) for(double tolerance:new double[]{0,5,60}) {
                    int w=dim[0],h=dim[1],n=2;while(n<1.5*Math.max(w,h))n*=2;
                    int x=(int)Math.round((n-w)/2.0),y=(int)Math.round((n-h)/2.0);
                    float[] values=new float[w*h];for(int i=0;i<values.length;i++)values[i]=((i*37+(i/w)*13)%256)/13.0f-3.0f;
                    ij.plugin.filter.FFTFilter fft=new ij.plugin.filter.FFTFilter();
                    ij.process.ImageProcessor padded=fft.tileMirror(new FloatProcessor(w,h,values),n,n,x,y);
                    ij.process.FHT fht=new ij.process.FHT(padded);fht.setShowProgress(false);fht.transform();
                    filter.invoke(fft,fht,2.0*40/n,2.0*3/n,direction,(100-tolerance)/100);
                    fht.inverseTransform();fht.setRoi(x,y,w,h);
                    for(float v:(float[])fht.crop().getPixels())out.writeFloat(v);
                }
            } catch (Exception e) { throw new RuntimeException(e); }
            return;
        }
        if (args[0].equals("fourier_generate")) {
            int[][] dims={{1,1},{2,2},{3,5},{8,8},{10,6}};
            try (java.io.DataOutputStream out=new java.io.DataOutputStream(new java.io.BufferedOutputStream(java.nio.file.Files.newOutputStream(folder.resolve("java-fourier.bin"))))) {
                for(int type:new int[]{8,16,32,24})for(int[] dim:dims) {
                    int w=dim[0],h=dim[1];ij.process.ImageProcessor ip;
                    if(type==8){byte[] p=new byte[w*h];for(int i=0;i<p.length;i++)p[i]=(byte)((i*37+(i/w)*13+17)%256);ip=new ByteProcessor(w,h,p,null);}
                    else if(type==16){short[] p=new short[w*h];for(int i=0;i<p.length;i++)p[i]=(short)(((i*37+(i/w)*13+17)%256)*201);ip=new ShortProcessor(w,h,p,null);}
                    else if(type==32){float[] p=new float[w*h];for(int i=0;i<p.length;i++)p[i]=((i*37+(i/w)*13+17)%256)/13.0f-3.0f;ip=new FloatProcessor(w,h,p);}
                    else {int[] p=new int[w*h];for(int i=0;i<p.length;i++){int v=(i*37+(i/w)*13+17)%256;p[i]=0xff000000|(v<<16)|(((v*3+5)%256)<<8)|((255-v*7%256)&255);}ip=new ColorProcessor(w,h,p);}
                    ImagePlus source=new ImagePlus("src",ip);
                    ImagePlus spectrum=ij.plugin.FFT.forward(source);
                    ij.process.FHT fht=(ij.process.FHT)spectrum.getProperty("FHT");
                    int n=fht.getWidth();out.writeInt(n);
                    for(float v:(float[])fht.getPixels())out.writeFloat(v);
                    out.write((byte[])spectrum.getProcessor().getPixels());
                    ij.process.ImageProcessor raw=fht.getRawPowerSpectrum();ij.plugin.FFT.swapQuadrants(raw);
                    for(float v:(float[])raw.getPixels())out.writeFloat(v);
                    ImageStack complex=fht.getComplexTransform();
                    for(int slice=1;slice<=2;slice++)for(float v:(float[])complex.getPixels(slice))out.writeFloat(v);
                    for(int mode=0;mode<3;mode++) {
                        ImagePlus fft=ij.plugin.FFT.forward(source);
                        if(mode>0)fft.getProcessor().set(1%n,1%n,mode==1?0:255);
                        ImagePlus result=ij.plugin.FFT.inverse(fft);
                        ij.process.ImageProcessor resultIp=result.getProcessor();
                        if(type==8)resultIp=resultIp.convertToByte(false);
                        if(type==16)resultIp=resultIp.convertToShort(false);
                        for(int i=0;i<w*h;i++) {
                            if(type==24){int v=resultIp.get(i);out.writeFloat((v>>16)&255);out.writeFloat((v>>8)&255);out.writeFloat(v&255);}
                            else out.writeFloat(resultIp.getf(i));
                        }
                    }
                }
            } catch(java.io.IOException e) {throw new RuntimeException(e);}
            return;
        }
        if (args[0].equals("rolling_background_generate")) {
            final int w=37,h=25;
            try (java.io.DataOutputStream out=new java.io.DataOutputStream(new java.io.BufferedOutputStream(java.nio.file.Files.newOutputStream(folder.resolve("java-rolling-background.bin"))))) {
                for(boolean paraboloid:new boolean[]{false,true})for(int type:new int[]{8,16,32,24})for(double radius:new double[]{3,12,50,120})
                  for(boolean smooth:new boolean[]{false,true})for(boolean light:new boolean[]{false,true})
                  for(boolean inverted:new boolean[]{false,true})for(boolean create:new boolean[]{false,true})
                  for(boolean separate:new boolean[]{false,true}) {
                    if(type!=24 && separate || type==24 && inverted) continue;
                    ij.process.ImageProcessor ip;
                    if(type==8){byte[] p=new byte[w*h];for(int i=0;i<p.length;i++)p[i]=(byte)((i*37+(i/w)*13+(i%w)*(i/w)%67)%256);ip=new ByteProcessor(w,h,p,null);}
                    else if(type==16){short[] p=new short[w*h];for(int i=0;i<p.length;i++)p[i]=(short)(((i*37+(i/w)*13+(i%w)*(i/w)%67)%256)*201);ip=new ShortProcessor(w,h,p,null);}
                    else if(type==32){float[] p=new float[w*h];for(int i=0;i<p.length;i++)p[i]=((i*37+(i/w)*13+(i%w)*(i/w)%67)%256)/13.0f-3.0f;p[70]=Float.NaN;ip=new FloatProcessor(w,h,p);}
                    else {int[] p=new int[w*h];for(int i=0;i<p.length;i++){int v=(i*37+(i/w)*13+(i%w)*(i/w)%67)%256;p[i]=0xff000000|(v<<16)|(((v*3+5)%256)<<8)|((255-v*7%256)&255);}ip=new ColorProcessor(w,h,p);}
                    if(inverted) ip.invertLut();
                    ij.plugin.filter.BackgroundSubtracter filter=new ij.plugin.filter.BackgroundSubtracter();
                    if(type==24 && !separate) filter.rollingBallBrightnessBackground((ColorProcessor)ip,radius,create,light,paraboloid,smooth,true);
                    else filter.rollingBallBackground(ip,radius,create,light,paraboloid,smooth,true);
                    for(int i=0;i<w*h;i++) {
                        if(type==24){int v=ip.get(i);out.writeFloat((v>>16)&255);out.writeFloat((v>>8)&255);out.writeFloat(v&255);}
                        else out.writeFloat(ip.getf(i));
                    }
                }
            } catch(java.io.IOException e) { throw new RuntimeException(e); }
            return;
        }
        if (args[0].equals("dicom_sample_generate")) {
            ij.plugin.DICOM image=new ij.plugin.DICOM();
            image.run(Path.of("Windows/ImageJ-Rust/upstream/tests/data/01.dcm").toAbsolutePath().toString());
            if(image.getWidth()==0 || image.getHeight()==0) throw new AssertionError("unable to open upstream DICOM sample");
            try (java.io.DataOutputStream out=new java.io.DataOutputStream(new java.io.BufferedOutputStream(java.nio.file.Files.newOutputStream(folder.resolve("java-dicom-sample.bin"))))) {
                out.writeInt(image.getWidth()); out.writeInt(image.getHeight()); out.writeInt(image.getStackSize());
                Calibration cal=image.getCalibration();
                out.writeDouble(cal.pixelWidth); out.writeDouble(cal.pixelHeight); out.writeDouble(cal.pixelDepth);
                out.writeBoolean(image.getProcessor().isInvertedLut());
                for(int z=1;z<=image.getStackSize();z++) {
                    ij.process.ImageProcessor ip=image.getStack().getProcessor(z);
                    for(int i=0;i<image.getWidth()*image.getHeight();i++) out.writeFloat((float)cal.getCValue(ip.getf(i)));
                }
            } catch(java.io.IOException e) { throw new RuntimeException(e); }
            System.out.println("ImageJ real DICOM reference generated");
            return;
        }
        if (args[0].equals("dicom_verify")) {
            String[] names={"explicit","big-endian","planar-rgb","inverted"};
            for(String name:names) {
                ij.plugin.DICOM image=new ij.plugin.DICOM();
                image.run(folder.resolve("rust-dicom-"+name+".dcm").toString());
                if(image.getWidth()!=3 || image.getHeight()!=2 || image.getStackSize()!=2)
                    throw new AssertionError("DICOM dimensions "+name);
                if(image.getCalibration().pixelWidth!=0.25 || image.getCalibration().pixelHeight!=0.5 || image.getCalibration().pixelDepth!=2.0)
                    throw new AssertionError("DICOM calibration "+name);
                for(int z=1;z<=2;z++)for(int i=0;i<6;i++) {
                    ij.process.ImageProcessor ip=image.getStack().getProcessor(z);
                    if(name.equals("planar-rgb")) {
                        int expected=((i+1)<<16)|((i+11)<<8)|(i+21);
                        if((ip.get(i)&0xffffff)!=expected) throw new AssertionError("RGB "+i);
                    } else {
                        int[] expected=name.equals("big-endian")?new int[]{0,1,65535,3,30000,40000}:new int[]{0,1,255,3,100,200};
                        if(ip.get(i)!=expected[i]) throw new AssertionError(name+" pixel "+i+"="+ip.get(i));
                    }
                }
                if(image.getProcessor().isInvertedLut()!=name.equals("inverted")) throw new AssertionError("DICOM LUT "+name);
            }
            System.out.println("ImageJ DICOM fixtures verified");
            return;
        }
        if (args[0].equals("fits_generate")) {
            ij.process.ImageProcessor[] processors = {
                new ByteProcessor(3,2,new byte[]{0,1,(byte)255,3,100,(byte)200},null),
                new ShortProcessor(3,2,new short[]{0,1,(short)65535,3,30000,(short)40000},null),
                new FloatProcessor(3,2,new float[]{-2.5f,1.25f,1000f,0f,-1f,5.5f})
            };
            int[] bits={8,16,32};
            for(int i=0;i<bits.length;i++) {
                ImagePlus image = new ImagePlus("fits",processors[i]);
                ij.WindowManager.setTempCurrentImage(image);
                new ij.plugin.FITS_Writer().run(folder.resolve("java-fits-"+bits[i]+".fits").toString());
            }
            ij.WindowManager.setTempCurrentImage(null);
            return;
        }
        if (args[0].equals("fits_verify")) {
            float[][] expected={{0,1,255,3,100,200},{0,1,65535,3,30000,40000},{-2.5f,1.25f,1000f,0,-1,5.5f}};
            int[] bits={8,16,32};
            for(int i=0;i<bits.length;i++) {
                ij.plugin.FITS_Reader image = new ij.plugin.FITS_Reader();
                image.run(folder.resolve("rust-fits-"+bits[i]+".fits").toString());
                if(image.getWidth()!=3 || image.getHeight()!=2 || image.getStackSize()!=2) throw new AssertionError("FITS dimensions "+bits[i]);
                for(int page=1;page<=2;page++)for(int p=0;p<6;p++) {
                    float v=image.getStack().getProcessor(page).getf(p);
                    if(v!=expected[i][p]) throw new AssertionError("FITS "+bits[i]+" page "+page+" pixel "+p+": "+v);
                }
            }
            System.out.println("ImageJ FITS stack import verified");
            return;
        }
        if (args[0].equals("skeleton_generate")) {
            try (java.io.DataOutputStream out = new java.io.DataOutputStream(java.nio.file.Files.newOutputStream(folder.resolve("java-skeleton.bin")))) {
                int[][] sizes = {{1,1},{1,9},{9,1},{2,2},{3,3},{4,5},{9,7},{16,12},{31,19}};
                for (int[] size : sizes) for (int seed=0; seed<20; seed++) {
                    int w=size[0], h=size[1], random=seed+1; byte[] pixels=new byte[w*h];
                    for(int i=0;i<pixels.length;i++) {
                        random = random * 1664525 + 1013904223;
                        pixels[i] = (byte)(seed==0 ? 0 : seed==1 ? 255 : (random >>> 24) < seed*12 ? 255 : 0);
                    }
                    out.writeInt(w); out.writeInt(h); out.write(pixels);
                    ByteProcessor bp = new ByteProcessor(w,h,pixels.clone(),null);
                    new ij.process.BinaryProcessor(bp).skeletonize(255);
                    out.write((byte[])bp.getPixels());
                }
            } catch (java.io.IOException e) { throw new RuntimeException(e); }
            return;
        }
        if (args[0].equals("bin_calibration_generate")) {
            ImageStack stack=new ImageStack(4,4);
            for(int z=0;z<4;z++){short[] p=new short[16];for(int i=0;i<16;i++)p[i]=(short)(z*100+i);stack.addSlice(new ShortProcessor(4,4,p,null));}
            ImagePlus image=new ImagePlus("calibrated",stack);
            Calibration cal=image.getCalibration();cal.pixelWidth=0.5;cal.pixelHeight=1.25;cal.pixelDepth=2.5;cal.setUnit("um");
            if(!new FileSaver(image).saveAsTiffStack(folder.resolve("java-bin-calibration.tif").toString()))throw new AssertionError("save");
            return;
        }
        if (args[0].equals("bin_calibration_verify")) {
            ImagePlus image=IJ.openImage(folder.resolve("rust-bin-calibration.tif").toString());
            if(image==null || image.getStackSize()!=2)throw new AssertionError("stack size");
            Calibration cal=image.getCalibration();
            if(cal.pixelWidth!=1.0 || cal.pixelHeight!=2.5 || cal.pixelDepth!=5.0)throw new AssertionError("calibration "+cal.pixelWidth+" "+cal.pixelHeight+" "+cal.pixelDepth);
            System.out.println("ImageJ binning calibration verified");
            return;
        }
        if (args[0].equals("binning_rgb_probe")) {
            int[] p=new int[25];for(int i=0;i<25;i++){int v=i*17%256;p[i]=0xff000000|(v<<16)|((255-v)<<8)|(v/2);}
            ColorProcessor cp=new ColorProcessor(5,5,p);ImagePlus imp=new ImagePlus("bin",cp);
            ImagePlus out=new ij.plugin.Binner().shrink(imp,2,2,1,ij.plugin.Binner.SUM);
            System.out.printf("input=%08x output=%08x bit=%d%n",cp.get(0,0),out.getProcessor().get(0,0),imp.getBitDepth());
            return;
        }
        if (args[0].equals("binning_generate")) {
            try(java.io.DataOutputStream out=new java.io.DataOutputStream(java.nio.file.Files.newOutputStream(folder.resolve("java-binning.bin")))) {
                for(int type:new int[]{8,16,32,24})for(int method=0;method<5;method++)for(int zbin:new int[]{1,2})for(boolean inverted:new boolean[]{false,true}) {
                    if(type==24 && inverted)continue;
                    ImageStack stack=new ImageStack(5,5);
                    for(int z=0;z<5;z++) {
                        if(type==8){byte[] p=new byte[25];for(int i=0;i<25;i++)p[i]=(byte)((z*39+i*17)%256);stack.addSlice(new ByteProcessor(5,5,p,null));}
                        else if(type==16){short[] p=new short[25];for(int i=0;i<25;i++)p[i]=(short)(((z*39+i*17)%256)*200);stack.addSlice(new ShortProcessor(5,5,p,null));}
                        else if(type==32){float[] p=new float[25];for(int i=0;i<25;i++)p[i]=(z*39+i*17)%256/7.0f-3.0f;p[6]=Float.NaN;stack.addSlice(new FloatProcessor(5,5,p));}
                        else {int[] p=new int[25];for(int i=0;i<25;i++){int v=(z*39+i*17)%256;p[i]=0xff000000|(v<<16)|((255-v)<<8)|(v/2);}stack.addSlice(new ColorProcessor(5,5,p));}
                    }
                    ImagePlus imp=new ImagePlus("bin",stack);
                    if(inverted){imp.getProcessor().invertLut();stack.setColorModel(imp.getProcessor().getColorModel());}
                    ij.plugin.Binner binner=new ij.plugin.Binner();
                    java.lang.reflect.Field selected=ij.plugin.Binner.class.getDeclaredField("method");selected.setAccessible(true);selected.setInt(binner,method);
                    ImagePlus result=binner.shrink(imp,2,2,zbin,method);
                    for(int z=1;z<=result.getStackSize();z++){ij.process.ImageProcessor ip=result.getStack().getProcessor(z);for(int y=0;y<2;y++)for(int x=0;x<2;x++){
                        if(type==24){int v=ip.get(x,y);out.writeFloat((v>>16)&255);out.writeFloat((v>>8)&255);out.writeFloat(v&255);}else out.writeFloat(ip.getf(x,y));
                    }}
                }
            }catch(java.io.IOException | ReflectiveOperationException e){throw new RuntimeException(e);}
            return;
        }
        if (args[0].equals("resize_line_generate")) {
            try(java.io.DataOutputStream out=new java.io.DataOutputStream(java.nio.file.Files.newOutputStream(folder.resolve("java-resize-line.bin")))) {
                for(boolean vertical:new boolean[]{false,true})for(int target:new int[]{1,3,9})for(int method=0;method<3;method++)for(boolean average:new boolean[]{false,true})for(int type:new int[]{8,16,32}) {
                    int w=vertical?1:5,h=vertical?5:1,dw=vertical?3:target,dh=vertical?target:3;
                    ij.process.ImageProcessor ip;
                    if(type==8)ip=new ByteProcessor(w,h,new byte[]{3,10,60,(byte)180,(byte)250},null);
                    else if(type==16)ip=new ShortProcessor(w,h,new short[]{3,1000,12000,30000,(short)60000},null);
                    else ip=new FloatProcessor(w,h,new float[]{0.5f,1.5f,3f,6f,12f});
                    ip.setInterpolationMethod(method);
                    ij.process.ImageProcessor resized=ip.resize(dw,dh,average);
                    for(int y=0;y<dh;y++)for(int x=0;x<dw;x++)out.writeFloat(resized.getf(x,y));
                }
            }catch(java.io.IOException e){throw new RuntimeException(e);}
            return;
        }
        if (args[0].equals("resize_generate")) {
            try(java.io.DataOutputStream out=new java.io.DataOutputStream(java.nio.file.Files.newOutputStream(folder.resolve("java-resize.bin")))) {
                int[][] dims={{9,8},{3,2},{3,8},{1,4},{6,5}};
                for(int[] d:dims)for(int method=0;method<3;method++)for(boolean average:new boolean[]{false,true})for(int type:new int[]{8,16,32,24}) {
                    ij.process.ImageProcessor ip;
                    if(type==8) {byte[] p=new byte[30];for(int y=0;y<5;y++)for(int x=0;x<6;x++)p[y*6+x]=(byte)((x*31+y*17+x*y*3)%256);ip=new ByteProcessor(6,5,p,null);}
                    else if(type==16) {short[] p=new short[30];for(int y=0;y<5;y++)for(int x=0;x<6;x++)p[y*6+x]=(short)(((x*31+y*17+x*y*3)%256)*200);ip=new ShortProcessor(6,5,p,null);}
                    else if(type==32) {float[] p=new float[30];for(int y=0;y<5;y++)for(int x=0;x<6;x++)p[y*6+x]=((x*31+y*17+x*y*3)%256)/7.0f;p[14]=Float.NaN;ip=new FloatProcessor(6,5,p);}
                    else {int[] p=new int[30];for(int y=0;y<5;y++)for(int x=0;x<6;x++){int v=(x*31+y*17+x*y*3)%256;p[y*6+x]=(v<<16)|((255-v)<<8)|(v/2);}ip=new ColorProcessor(6,5,p);}
                    ip.setInterpolationMethod(method);
                    ij.process.ImageProcessor resized=ip.resize(d[0],d[1],average);
                    for(int y=0;y<d[1];y++)for(int x=0;x<d[0];x++) {
                        if(type==24){int v=resized.get(x,y);out.writeFloat((v>>16)&255);out.writeFloat((v>>8)&255);out.writeFloat(v&255);}
                        else out.writeFloat(resized.getf(x,y));
                    }
                }
            }catch(java.io.IOException e){throw new RuntimeException(e);}
            return;
        }
        if (args[0].equals("png16_verify")) {
            try {
                for (int channels : new int[]{3,4}) {
                    java.awt.image.BufferedImage image=javax.imageio.ImageIO.read(folder.resolve("rust-"+channels+"channel16.png").toFile());
                    if(image==null || image.getRaster().getNumBands()!=channels || image.getRaster().getSampleModel().getSampleSize(0)!=16) throw new AssertionError("PNG16 channels");
                    for(int x=0;x<2;x++)for(int c=0;c<channels;c++) if(image.getRaster().getSample(x,0,c)!=(x+1)*1000+c*10000) throw new AssertionError("PNG16 sample");
                    ImagePlus imported=IJ.openImage(folder.resolve("rust-"+channels+"channel16.png").toString());
                    System.out.println("ImageJ PNG " + channels + " channels: " + (imported==null ? "unavailable" : "bitDepth="+imported.getBitDepth()+" channels="+imported.getNChannels()));
                    if(channels==3) {
                        if(imported==null || imported.getNChannels()!=3 || imported.getBitDepth()!=16) throw new AssertionError("ImageJ PNG16 RGB");
                        for(int c=0;c<3;c++)for(int x=0;x<2;x++) if(imported.getStack().getProcessor(c+1).get(x,0)!=(x+1)*1000+c*10000) throw new AssertionError("ImageJ PNG16 sample");
                    }
                }
                System.out.println("16-bit PNG components verified with ImageIO");
            } catch(java.io.IOException e) {throw new RuntimeException(e);}
            return;
        }
        if (args[0].equals("rgb16_verify")) {
            for (String kind : new String[]{"single","stack"}) {
                ImagePlus image=IJ.openImage(folder.resolve("rust-rgb16-"+kind+".tif").toString());
                int pages=kind.equals("single")?1:2;
                if(image==null || image.getStackSize()!=pages*3) throw new AssertionError("RGB16 stack size "+kind);
                for(int z=0;z<pages;z++)for(int c=0;c<3;c++) {
                    ij.process.ImageProcessor ip=image.getStack().getProcessor(z*3+c+1);
                    if(ip.get(0,0)!=10000*c+100*z+1 || ip.get(1,0)!=10000*c+100*z+2) throw new AssertionError("RGB16 pixel "+kind+" "+z+" "+c);
                }
            }
            System.out.println("ImageJ reads exported 16-bit RGB pages");
            return;
        }
        if (args[0].equals("rgb48_generate")) {
            try {
                for (boolean little : new boolean[]{false,true}) {
                    Prefs.intelByteOrder=little;
                    ij.io.FileInfo fi=new ij.io.FileInfo();
                    fi.fileType=ij.io.FileInfo.RGB48; fi.width=3; fi.height=2; fi.nImages=3;
                    fi.pixels=new Object[]{new short[]{0,1,2,300,400,500},new short[]{1000,1001,1002,1300,1400,1500},new short[]{(short)60000,(short)60001,(short)60002,(short)60300,(short)60400,(short)60500}};
                    Path file=folder.resolve("java-rgb48-"+little+".tif");
                    try(java.io.OutputStream out=java.nio.file.Files.newOutputStream(file)) {new ij.io.TiffEncoder(fi).write(out);}
                    ImagePlus image=IJ.openImage(file.toString());
                    if(image==null || image.getNChannels()!=3 || image.getStack().getProcessor(3).get(2,1)!=60500) throw new AssertionError("RGB48 ImageJ read");
                    fi.nImages=3; fi.description="ImageJ=1.54u\nimages=2\n";
                    Path contiguous=folder.resolve("java-rgb48-contiguous-"+little+".tif");
                    try(java.io.OutputStream out=java.nio.file.Files.newOutputStream(contiguous)) {
                        new ij.io.TiffEncoder(fi).write(out);
                        for(int i=0;i<6;i++) for(int c=0;c<3;c++) {
                            int value=2000+c*10000+i;
                            if(little) {out.write(value&255);out.write(value>>>8);} else {out.write(value>>>8);out.write(value&255);}
                        }
                    }
                }
            } catch(java.io.IOException e) {throw new RuntimeException(e);}
            return;
        }
        if (args[0].equals("contiguous_generate")) {
            try {
                for (boolean little : new boolean[]{false,true}) for (int depth : new int[]{8,16,32,24}) {
                    Prefs.intelByteOrder=little;
                    ImageStack stack=new ImageStack(3,2);
                    for(int z=0;z<3;z++) {
                        if(depth==8) {byte[] p=new byte[6]; for(int i=0;i<6;i++)p[i]=(byte)(z*50+i*3);stack.addSlice(new ByteProcessor(3,2,p,null));}
                        else if(depth==16) {short[] p=new short[6];for(int i=0;i<6;i++)p[i]=(short)(z*10000+i*1000);stack.addSlice(new ShortProcessor(3,2,p,null));}
                        else if(depth==32) {float[] p=new float[6];for(int i=0;i<6;i++)p[i]=z*10+i*0.25f-2.5f;stack.addSlice(new FloatProcessor(3,2,p));}
                        else {int[] p=new int[6];for(int i=0;i<6;i++)p[i]=((z*50+i)<<16)|((z*30+i*2)<<8)|(z*20+i*3);stack.addSlice(new ColorProcessor(3,2,p));}
                    }
                    Path path=folder.resolve("java-contiguous-"+depth+"-"+little+".tif");
                    if(!new FileSaver(new ImagePlus("reference",stack)).saveAsTiffStack(path.toString()))throw new AssertionError("stack save");
                    try(java.io.RandomAccessFile f=new java.io.RandomAccessFile(path.toFile(),"rw")) {
                        f.seek(8);int a=f.readUnsignedByte(),b=f.readUnsignedByte();int n=little ? a|(b<<8) : (a<<8)|b;
                        f.seek(8+2+n*12);f.writeInt(0);
                    }
                    ImagePlus reopened=IJ.openImage(path.toString());
                    if(reopened==null || reopened.getStackSize()!=3) throw new AssertionError("ImageJ contiguous load");
                }
            } catch(java.io.IOException e) { throw new RuntimeException(e); }
            return;
        }
        if (args[0].equals("lut_files_generate")) {
            try {
                byte[] raw=new byte[768];
                for(int i=0;i<256;i++){raw[i]=(byte)i; raw[256+i]=(byte)(255-i);raw[512+i]=(byte)(i/2);}
                java.nio.file.Files.write(folder.resolve("java-table.lut"),raw);
                try (java.io.DataOutputStream out=new java.io.DataOutputStream(java.nio.file.Files.newOutputStream(folder.resolve("java-nih.lut")))) {
                    out.writeBytes("ICOL");out.writeShort(1);out.writeShort(3);out.writeShort(0);out.writeShort(2);out.writeLong(0);out.writeLong(0);out.writeInt(0);
                    out.write(new byte[]{0,64,(byte)255, (byte)255,100,0, 20,40,90});out.write(new byte[759]);
                }
                StringBuilder text=new StringBuilder("Index\tRed\tGreen\tBlue\n");
                for(int i=0;i<256;i++)text.append(i).append('\t').append(i).append('\t').append(255-i).append('\t').append(i/2).append('\n');
                java.nio.file.Files.writeString(folder.resolve("java-table.txt"),text.toString());
                for(String file : new String[]{"java-table.lut","java-nih.lut","java-table.txt"}) {
                    ij.process.LUT lut=LutLoader.openLut(folder.resolve(file).toString());
                    if(lut==null)throw new AssertionError("Cannot open "+file);
                    byte[] actual=lut.getBytes();
                    java.nio.file.Files.write(folder.resolve(file+".reference"),actual);
                }
            } catch (java.io.IOException e) { throw new RuntimeException(e); }
            return;
        }
        if (args[0].equals("lut_files_verify")) {
            try {
                java.awt.image.IndexColorModel lut=LutLoader.open(folder.resolve("rust-table.lut").toString());
                for(int i=0;i<256;i++)if(lut.getRed(i)!=i || lut.getGreen(i)!=255-i || lut.getBlue(i)!=i/2)throw new AssertionError("LUT index "+i);
                System.out.println("ImageJ LUT file verified");
            } catch (java.io.IOException e) { throw new RuntimeException(e); }
            return;
        }
        if (args[0].equals("lut_generate")) {
            for (int depth : new int[]{8,16,32}) {
                byte[] r=new byte[256],g=new byte[256],b=new byte[256];
                for(int i=0;i<256;i++){r[i]=(byte)i;g[i]=(byte)(255-i);b[i]=(byte)(i/2);}
                java.awt.image.IndexColorModel colors=new java.awt.image.IndexColorModel(8,256,r,g,b);
                ij.process.ImageProcessor ip;
                if(depth==8) ip=new ByteProcessor(3,2,new byte[]{0,1,20,80,(byte)200,(byte)255},colors);
                else if(depth==16) ip=new ShortProcessor(3,2,new short[]{0,1,20,80,200,4095},colors);
                else ip=new FloatProcessor(3,2,new float[]{0,1,20,80,200,4095},colors);
                if(!new FileSaver(new ImagePlus("reference",ip)).saveAsTiff(folder.resolve("java-lut-"+depth+".tif").toString())) throw new AssertionError("save");
            }
            return;
        }
        if (args[0].equals("lut_verify")) {
            for (int depth : new int[]{8,16,32}) {
                ImagePlus image=IJ.openImage(folder.resolve("rust-lut-"+depth+".tif").toString());
                if(image==null || image.getBitDepth()!=depth) throw new AssertionError("depth "+depth);
                ij.process.LUT lut=image.getProcessor().getLut();
                for(int i=0;i<256;i++) if(lut.getRed(i)!=i || lut.getGreen(i)!=255-i || lut.getBlue(i)!=i/2) throw new AssertionError("LUT depth="+depth+" index="+i);
                int[] values=depth==8 ? new int[]{0,1,20,80,200,255} : new int[]{0,1,20,80,200,4095};
                for(int i=0;i<6;i++) if(image.getProcessor().getf(i%3,i/3)!=values[i]) throw new AssertionError("pixel");
            }
            System.out.println("ImageJ TIFF LUTs and samples verified");
            return;
        }
        if (args[0].equals("tophat_generate")) {
            try (java.io.DataOutputStream out = new java.io.DataOutputStream(java.nio.file.Files.newOutputStream(folder.resolve("java-tophat.bin")))) {
                int[] data={10,15,60,20,9,5, 7,6,220,80,0,9, 30,20,30,40,20,10, 11,180,5,0,70,45};
                for (boolean light : new boolean[]{false,true}) for (int depth : new int[]{8,16,32}) for (boolean inverted : new boolean[]{false,true}) for (boolean roi : new boolean[]{false,true}) {
                    ij.process.ImageProcessor ip;
                    if(depth==8) { byte[] p=new byte[24]; for(int i=0;i<24;i++)p[i]=(byte)data[i]; ip=new ByteProcessor(6,4,p,null); }
                    else if(depth==16) { short[] p=new short[24]; for(int i=0;i<24;i++)p[i]=(short)(data[i]*200); ip=new ShortProcessor(6,4,p,null); }
                    else { float[] p=new float[24]; for(int i=0;i<24;i++)p[i]=data[i]/7.0f; p[8]=Float.NaN; ip=new FloatProcessor(6,4,p); }
                    if(inverted) ip.invertLut();
                    if(roi) ip.setRoi(1,1,4,2);
                    new RankFilters().rank(ip,2.0,RankFilters.TOP_HAT,0,50f,light,false);
                    for(int i=0;i<24;i++)out.writeFloat(ip.getf(i%6,i/6));
                }
            } catch (java.io.IOException e) { throw new RuntimeException(e); }
            ij.util.ThreadUtil.threadPoolExecutor.shutdown();
            return;
        }
        if (args[0].equals("rank_advanced")) {
            try (java.io.DataOutputStream out = new java.io.DataOutputStream(java.nio.file.Files.newOutputStream(folder.resolve("java-rank-advanced.bin")))) {
                int[] data={5,5,5,5,5,5, 5,5,250,5,0,5, 5,5,5,5,5,5, 5,180,5,0,5,5};
                for (int mode=0; mode<5; mode++) for (int depth : new int[]{8,16,32}) for (boolean inverted : new boolean[]{false,true}) {
                    if (mode==2 && depth!=32) continue;
                    ij.process.ImageProcessor ip;
                    if (depth==8) { byte[] p=new byte[24]; for(int i=0;i<24;i++)p[i]=(byte)data[i]; ip=new ByteProcessor(6,4,p,null); }
                    else if (depth==16) { short[] p=new short[24]; for(int i=0;i<24;i++)p[i]=(short)(data[i]*200); ip=new ShortProcessor(6,4,p,null); }
                    else { float[] p=new float[24]; for(int i=0;i<24;i++)p[i]=data[i]; p[8]=Float.NaN; ip=new FloatProcessor(6,4,p); }
                    if(inverted) ip.invertLut();
                    ip.setRoi(1,1,4,2);
                    int type = mode<2 ? RankFilters.OUTLIERS : mode==2 ? RankFilters.REMOVE_NAN : mode==3 ? RankFilters.OPEN : RankFilters.CLOSE;
                    new RankFilters().rank(ip,2.0,type,mode==1 ? RankFilters.DARK_OUTLIERS : RankFilters.BRIGHT_OUTLIERS,25f);
                    for(int i=0;i<24;i++) out.writeFloat(ip.getf(i%6,i/6));
                }
            } catch (java.io.IOException e) { throw new RuntimeException(e); }
            ij.util.ThreadUtil.threadPoolExecutor.shutdown();
            return;
        }
        if (args[0].equals("rank_extended")) {
            try (java.io.DataOutputStream out = new java.io.DataOutputStream(java.nio.file.Files.newOutputStream(folder.resolve("java-rank-extended.bin")))) {
                float[] base={Float.NaN,Float.POSITIVE_INFINITY,-10,2,2,8,0,0,3,4,9,-3,Float.NEGATIVE_INFINITY,3,4,Float.NaN,7,2,1,1,1,5,6,8};
                for (double radius : new double[]{8,12}) for (int method : new int[]{1,2,4}) {
                    FloatProcessor ip = new FloatProcessor(6,4,base.clone());
                    new RankFilters().rank(ip,radius,method);
                    for (int i=0;i<24;i++) out.writeFloat(ip.getf(i%6,i/6));
                }
            } catch (java.io.IOException e) { throw new RuntimeException(e); }
            ij.util.ThreadUtil.threadPoolExecutor.shutdown();
            return;
        }
        if (args[0].equals("rank_generate")) {
            try (java.io.DataOutputStream out = new java.io.DataOutputStream(java.nio.file.Files.newOutputStream(folder.resolve("java-rank.bin")))) {
                int[] data = {0,10,30,90,255,20,40,60,80,100,3,7,200,5,2};
                for (double radius : new double[]{0.0,1.0,1.6,2.7}) for (int method : new int[]{0,1,2,3,4}) for (int depth : new int[]{8,16,32}) {
                    ij.process.ImageProcessor ip;
                    if (depth==8) { byte[] p=new byte[15]; for(int i=0;i<15;i++)p[i]=(byte)data[i]; ip=new ByteProcessor(5,3,p,null); }
                    else if(depth==16) { short[] p=new short[15]; for(int i=0;i<15;i++)p[i]=(short)(data[i]*200); ip=new ShortProcessor(5,3,p,null); }
                    else { float[] p=new float[15]; for(int i=0;i<15;i++)p[i]=data[i]/7.0f; p[2]=Float.NaN; ip=new FloatProcessor(5,3,p); }
                    new RankFilters().rank(ip,radius,method);
                    for(int i=0;i<15;i++) out.writeFloat(ip.getf(i%5,i/5));
                }
            } catch (java.io.IOException e) { throw new RuntimeException(e); }
            ij.util.ThreadUtil.threadPoolExecutor.shutdown();
            return;
        }
        if (args[0].equals("polygon_generate")) {
            try {
                int[] x={2,10,8,6,4,1}; int[] y={1,2,9,5,10,7};
                PolygonRoi roi = new PolygonRoi(x,y,x.length,Roi.POLYGON);
                roi.setName("多边形");
                new RoiEncoder(folder.resolve("java-polygon.roi").toString()).write(roi);
                java.nio.file.Files.write(folder.resolve("java-polygon.mask"), (byte[])roi.getMask().getPixels());
            } catch (java.io.IOException e) { throw new RuntimeException(e); }
            return;
        }
        if (args[0].equals("polygon_verify")) {
            try {
                Roi roi = new RoiDecoder(folder.resolve("rust-polygon.roi").toString()).getRoi();
                if (roi.getType()!=Roi.POLYGON || !"多边形".equals(roi.getName())) throw new AssertionError("polygon type/name");
                byte[] expected = java.nio.file.Files.readAllBytes(folder.resolve("java-polygon.mask"));
                if (!java.util.Arrays.equals(expected,(byte[])roi.getMask().getPixels())) throw new AssertionError("polygon mask");
                System.out.println("ImageJ polygon mask verified");
            } catch (java.io.IOException e) { throw new RuntimeException(e); }
            return;
        }
        if (args[0].equals("roi_generate")) {
            try {
                Roi[] rois = {new Roi(4, 6, 9, 11), new OvalRoi(15, 19, 7, 5), new Line(30, 12, 3, 40)};
                for (int i=0; i<rois.length; i++) {
                    rois[i].setName("选区😀" + i);
                    new RoiEncoder(folder.resolve("java-"+i+".roi").toString()).write(rois[i]);
                }
                try (java.util.zip.ZipOutputStream zip = new java.util.zip.ZipOutputStream(java.nio.file.Files.newOutputStream(folder.resolve("java-roiset.zip")))) {
                    for (int i=0; i<rois.length; i++) {
                        zip.putNextEntry(new java.util.zip.ZipEntry(rois[i].getName()+".roi"));
                        zip.write(RoiEncoder.saveAsByteArray(rois[i]));
                        zip.closeEntry();
                    }
                }
            } catch (java.io.IOException e) { throw new RuntimeException(e); }
            return;
        }
        if (args[0].equals("roi_verify")) {
            try {
                for (int i=0; i<3; i++) {
                    Roi roi = new RoiDecoder(folder.resolve("rust-"+i+".roi").toString()).getRoi();
                    if (!roi.getName().equals("选区😀"+i)) throw new AssertionError("ROI name");
                    java.awt.Rectangle b = roi.getBounds();
                    if (i==0 && (!b.equals(new java.awt.Rectangle(4,6,9,11)) || roi.getType()!=Roi.RECTANGLE)) throw new AssertionError("rectangle");
                    if (i==1 && (!b.equals(new java.awt.Rectangle(15,19,7,5)) || roi.getType()!=Roi.OVAL)) throw new AssertionError("oval");
                    if (i==2) {
                        Line l = (Line)roi;
                        if (l.x1d!=30 || l.y1d!=12 || l.x2d!=3 || l.y2d!=40) throw new AssertionError("line");
                    }
                }
                try (java.util.zip.ZipInputStream zip = new java.util.zip.ZipInputStream(java.nio.file.Files.newInputStream(folder.resolve("rust-roiset.zip")))) {
                    for (int i=0; i<3; i++) {
                        java.util.zip.ZipEntry entry = zip.getNextEntry();
                        if (entry==null || !entry.getName().equals("选区😀"+i+".roi")) throw new AssertionError("ZIP entry name");
                        Roi roi = new RoiDecoder(zip.readAllBytes(), entry.getName()).getRoi();
                        if (!roi.getName().equals("选区😀"+i)) throw new AssertionError("ZIP ROI name");
                        zip.closeEntry();
                    }
                    if (zip.getNextEntry()!=null) throw new AssertionError("ZIP extra entry");
                }
                System.out.println("ImageJ ROI geometry and names verified");
            } catch (java.io.IOException e) { throw new RuntimeException(e); }
            return;
        }
        if (args[0].equals("gaussian_roi")) {
            ByteProcessor b = new ByteProcessor(5,2,new byte[]{0,10,30,90,(byte)255,20,40,60,80,100},null);
            b.setRoi(2,0,1,1);
            new GaussianBlur().blurGaussian(b,1.0);
            for (int i=0;i<10;i++) System.out.print(b.get(i%5,i/5)+" ");
            System.out.println();
            return;
        }
        if (args[0].equals("gaussian")) {
            for (double sigma : new double[]{1.0, 12.0}) {
                ByteProcessor b = new ByteProcessor(5, 2, new byte[]{0,10,30,90,(byte)255,20,40,60,80,100}, null);
                FloatProcessor f = new FloatProcessor(5, 2, new float[]{0,0.5f,1,2,5,2,1,3,4,6});
                new GaussianBlur().blurGaussian(b,sigma);
                new GaussianBlur().blurGaussian(f,sigma);
                System.out.printf("sigma=%.0f byte=", sigma);
                for (int i=0;i<10;i++) System.out.print(b.get(i%5,i/5)+" ");
                System.out.print("float=");
                for (int i=0;i<10;i++) System.out.printf("%.8f ",f.getf(i%5,i/5));
                System.out.println();
            }
            return;
        }
        if (args[0].equals("area_fraction")) {
            ShortProcessor image = new ShortProcessor(3, 2, new short[]{0,10,20,30,40,50}, null);
            image.setRoi(1,0,2,2);
            image.setThreshold(20,40,ij.process.ImageProcessor.NO_LUT_UPDATE);
            for (int flags : new int[]{Measurements.AREA_FRACTION, Measurements.AREA_FRACTION | Measurements.LIMIT}) {
                ImageStatistics s = ImageStatistics.getStatistics(image, flags, null);
                System.out.printf("count=%d fraction=%.1f%n",s.pixelCount,s.areaFraction);
            }
            image.resetThreshold();
            System.out.printf("no threshold=%.1f%n",ImageStatistics.getStatistics(image, Measurements.AREA_FRACTION, null).areaFraction);
            return;
        }
        if (args[0].equals("new_image")) {
            for (int kind : new int[]{8,16,32,24}) {
                for (int fill : new int[]{ij.gui.NewImage.FILL_WHITE,ij.gui.NewImage.FILL_RAMP}) {
                    ImagePlus image = ij.gui.NewImage.createImage("test",4,1,1,kind,fill);
                    System.out.printf("%d %d inverted=%s ",kind,fill,image.getProcessor().isInvertedLut());
                    for (int i=0;i<4;i++) System.out.print(image.getProcessor().getf(i,0)+" ");
                    System.out.println();
                }
            }
            return;
        }
        if (args[0].equals("ppm16")) {
            try {
                Path file = folder.resolve("reference16.ppm");
                java.nio.file.Files.writeString(file, "P3\n2 1\n4095\n1 1024 4095  2048 500 2\n");
                ImageStack image = new ij.plugin.PGM_Reader().openFile(file.toString());
                for (int c=1; c<=image.size(); c++) {
                    System.out.printf("channel %d: %d %d%n", c, image.getProcessor(c).get(0,0), image.getProcessor(c).get(1,0));
                }
            } catch (java.io.IOException e) { throw new RuntimeException(e); }
            return;
        }
        if (args[0].equals("pgm")) {
            try {
                for (String data : new String[]{"P2\n3 1\n15\n0 7 15\n", "P2\n3 1\n4095\n0 1024 4095\n", "P1\n2 1\n0 1\n"}) {
                    Path file = folder.resolve("reference.pnm");
                    java.nio.file.Files.writeString(file, data);
                    ImageStack image = new ij.plugin.PGM_Reader().openFile(file.toString());
                    for (int i=0; i<image.getWidth(); i++) System.out.print(image.getProcessor(1).get(i, 0) + " ");
                    System.out.println();
                }
            } catch (java.io.IOException e) { throw new RuntimeException(e); }
            return;
        }
        if (args[0].equals("equalize")) {
            ByteProcessor a = new ByteProcessor(8, 1, new byte[]{0,10,10,10,20,30,30,(byte)255}, null);
            ShortProcessor b = new ShortProcessor(8, 1, new short[]{0,100,100,100,1000,(short)40000,(short)40000,(short)65535}, null);
            for (ij.process.ImageProcessor p : new ij.process.ImageProcessor[]{a,b}) {
                new ContrastEnhancer().equalize(p);
                for (int i=0; i<8; i++) System.out.print(p.get(i,0) + " ");
                System.out.println();
            }
            return;
        }
        if (args[0].equals("particle_stats")) {
            ByteProcessor image = new ByteProcessor(3,1,new byte[]{100,(byte)150,(byte)200},null);
            ImageStatistics s = ImageStatistics.getStatistics(image, Measurements.MEAN | Measurements.STD_DEV | Measurements.MIN_MAX | Measurements.CENTROID, null);
            System.out.printf("count=%d mean=%.1f std=%.1f min=%.1f max=%.1f centroid=%.1f,%.1f sum=%.1f%n", s.pixelCount, s.mean, s.stdDev, s.min, s.max, s.xCentroid, s.yCentroid, s.mean*s.pixelCount);
            return;
        }
        if (args[0].equals("color_stats")) {
            ColorProcessor image = new ColorProcessor(2,1,new int[]{0xff010000, 0xff020000});
            ImageStatistics stats = ImageStatistics.getStatistics(image, Measurements.MEAN | Measurements.CENTER_OF_MASS | Measurements.SKEWNESS | Measurements.KURTOSIS, null);
            System.out.printf("mean=%.9f mass=%.9f,%.9f skew=%.9f kurt=%.9f%n", stats.mean, stats.xCenterOfMass, stats.yCenterOfMass, stats.skewness, stats.kurtosis);
            return;
        }
        if (args[0].equals("median")) {
            for (ij.process.ImageProcessor p : new ij.process.ImageProcessor[]{
                    new ByteProcessor(4,1,new byte[]{1,2,3,4},null),
                    new ShortProcessor(4,1,new short[]{1,2,3,4},null),
                    new FloatProcessor(4,1,new float[]{1,2,3,4})}) {
                ImageStatistics stats = ImageStatistics.getStatistics(p, Measurements.MEDIAN | Measurements.MODE, null);
                System.out.printf("%s median=%.1f mode=%.9f%n", p.getClass().getSimpleName(), stats.median, stats.dmode);
            }
            return;
        }
        if (args[0].equals("centroid")) {
            ShortProcessor image = new ShortProcessor(3, 2, new short[]{0,10,20,30,40,50}, null);
            image.setRoi(1, 0, 2, 2);
            image.setThreshold(20, 40, ij.process.ImageProcessor.NO_LUT_UPDATE);
            Calibration scale = new Calibration();
            scale.pixelWidth = 2.0; scale.pixelHeight = 3.0;
            ImageStatistics stats = ImageStatistics.getStatistics(image, Measurements.CENTROID | Measurements.CENTER_OF_MASS | Measurements.SKEWNESS | Measurements.KURTOSIS | Measurements.LIMIT, scale);
            System.out.printf("centroid=%.2f,%.2f mass=%.9f,%.9f skew=%.9f kurt=%.9f count=%d%n", stats.xCentroid, stats.yCentroid, stats.xCenterOfMass, stats.yCenterOfMass, stats.skewness, stats.kurtosis, stats.pixelCount);
            for (ij.process.ImageProcessor p : new ij.process.ImageProcessor[]{new ByteProcessor(2,1), new ShortProcessor(2,1), new FloatProcessor(2,1)}) {
                stats = ImageStatistics.getStatistics(p, Measurements.CENTER_OF_MASS, null);
                System.out.printf("%s mass=%s,%s%n", p.getClass().getSimpleName(), stats.xCenterOfMass, stats.yCenterOfMass);
            }
            return;
        }
        if (args[0].equals("convert_raw")) {
            ShortProcessor s = new ShortProcessor(4, 1, new short[]{0, 100, 256, (short)65535}, null);
            FloatProcessor f = new FloatProcessor(7, 1, new float[]{Float.NaN, -1, 0.49f, 1.5f, 255.49f, 255.5f, 65536});
            for (ij.process.ImageProcessor p : new ij.process.ImageProcessor[]{s.convertToByte(false), f.convertToByte(false), f.convertToShort(false)}) {
                for (int i=0; i<p.getWidth(); i++) System.out.print(p.getf(i,0) + " ");
                System.out.println();
            }
            return;
        }
        if (args[0].equals("convert")) {
            ShortProcessor s = new ShortProcessor(5, 1, new short[]{0, 100, 500, 1000, (short)65535}, null);
            s.setMinAndMax(100, 1000);
            FloatProcessor f = new FloatProcessor(5, 1, new float[]{Float.NaN, -1, 0, 1, 2});
            f.setMinAndMax(0, 1);
            for (ij.process.ImageProcessor p : new ij.process.ImageProcessor[]{s.convertToByte(true), f.convertToByte(true), f.convertToShort(true), s.convertToFloat()}) {
                for (int i=0; i<5; i++) System.out.print(p.getf(i,0) + " ");
                System.out.println();
            }
            return;
        }
        if (args[0].equals("transforms")) {
            for (String op : new String[]{"log", "exp", "gamma"}) {
                ByteProcessor a = new ByteProcessor(5, 1, new byte[]{0, 1, 10, 100, (byte)255}, null);
                ShortProcessor b = new ShortProcessor(5, 1, new short[]{0, 1, 10, 100, 1000}, null);
                b.setMinAndMax(10, 1000);
                FloatProcessor c = new FloatProcessor(5, 1, new float[]{-1, 0, 1, 2, Float.NaN});
                if (op.equals("log")) { a.log(); b.log(); c.log(); }
                if (op.equals("exp")) { a.exp(); b.exp(); c.exp(); }
                if (op.equals("gamma")) { a.gamma(2); b.gamma(2); c.gamma(2); }
                System.out.print(op + " byte=");
                for (int i=0; i<5; i++) System.out.print(a.get(i, 0) + " ");
                System.out.print("short=");
                for (int i=0; i<5; i++) System.out.print(b.get(i, 0) + " ");
                System.out.print("float=");
                for (int i=0; i<5; i++) System.out.print(c.getf(i, 0) + " ");
                System.out.println();
            }
            return;
        }
        if (args[0].equals("unary")) {
            for (String operation : new String[]{"square", "sqrt", "abs"}) {
                FloatProcessor fp = new FloatProcessor(5, 1, new float[]{-4, 0, 2, 300, Float.NaN});
                ShortProcessor sp = new ShortProcessor(5, 1, new short[]{0, 1, 2, 300, (short)65535}, null);
                if (operation.equals("square")) { fp.sqr(); sp.sqr(); }
                if (operation.equals("sqrt")) { fp.sqrt(); sp.sqrt(); }
                if (operation.equals("abs")) { fp.abs(); sp.abs(); }
                System.out.print(operation + " float=");
                for (int i=0; i<5; i++) System.out.print(fp.getf(i, 0) + " ");
                System.out.print("short=");
                for (int i=0; i<5; i++) System.out.print(sp.get(i, 0) + " ");
                System.out.println();
            }
            return;
        }
        if (args[0].equals("calculator")) {
            for (int mode : new int[]{Blitter.ADD, Blitter.SUBTRACT, Blitter.MULTIPLY, Blitter.DIVIDE, Blitter.AVERAGE, Blitter.DIFFERENCE, Blitter.MIN, Blitter.MAX, Blitter.AND, Blitter.OR, Blitter.XOR}) {
                FloatProcessor a = new FloatProcessor(4, 1, new float[]{10, -2, 0, Float.NaN});
                FloatProcessor b = new FloatProcessor(4, 1, new float[]{4, 0, 0, 3});
                a.copyBits(b, 0, 0, mode);
                System.out.printf("%d: ", mode);
                for (int i=0; i<4; i++) System.out.print(a.getf(i, 0) + " ");
                System.out.println();
            }
            return;
        }
        if (args[0].equals("thresholds")) {
            int[][] samples = new int[5][256];
            for (int i=0; i<256; i++) {
                samples[0][i] = Math.max(0, 70-Math.abs(i-35)*3) + Math.max(0, 50-Math.abs(i-170)*2);
                samples[1][i] = Math.max(0, 100-i) + Math.max(0, 30-Math.abs(i-180));
                samples[2][i] = i % 7 == 0 ? (i*17 % 31)+1 : 0;
            }
            samples[3][0]=1000; samples[3][10]=3; samples[3][50]=2; samples[3][255]=1;
            samples[4][20]=3; samples[4][200]=2;
            for (int[] histogram : samples) {
                for (AutoThresholder.Method method : new AutoThresholder.Method[]{AutoThresholder.Method.Default, AutoThresholder.Method.IJ_IsoData, AutoThresholder.Method.IsoData, AutoThresholder.Method.Percentile, AutoThresholder.Method.Triangle, AutoThresholder.Method.MaxEntropy, AutoThresholder.Method.Moments, AutoThresholder.Method.Yen, AutoThresholder.Method.Li, AutoThresholder.Method.Intermodes, AutoThresholder.Method.Minimum, AutoThresholder.Method.Huang, AutoThresholder.Method.Shanbhag, AutoThresholder.Method.MinError, AutoThresholder.Method.RenyiEntropy})
                    System.out.printf("%s=%d ", method, new AutoThresholder().getThreshold(method, histogram.clone()));
                System.out.println();
            }
            return;
        }
        if (args[0].equals("lut")) {
            for (String name : new String[]{"fire", "ice"}) {
                java.awt.image.IndexColorModel lut = LutLoader.getLut(name);
                for (int i : new int[]{0, 1, 7, 8, 127, 128, 255})
                    System.out.printf("%s %d %d,%d,%d%n", name, i, lut.getRed(i), lut.getGreen(i), lut.getBlue(i));
            }
            return;
        }
        if (args[0].equals("rgbprojection2")) {
            ImageStack stack = new ImageStack(3, 1);
            stack.addSlice(null, new ColorProcessor(3, 1, new int[]{0xff0a1420, 0xff28503c, 0xff46642a}));
            stack.addSlice(null, new ColorProcessor(3, 1, new int[]{0xff142814, 0xff143250, 0xff326e0a}));
            ImagePlus source = new ImagePlus("rgb", stack);
            for (String operation : new String[]{"sum", "sd"}) {
                ImagePlus result = ZProjector.run(source, operation);
                System.out.print(operation + "=");
                for (int x=0; x<3; x++) System.out.printf("%06x ", result.getProcessor().getPixel(x, 0) & 0xffffff);
                System.out.println();
            }
            return;
        }
        if (args[0].equals("floatprojection")) {
            ImageStack stack = new ImageStack(4, 1);
            stack.addSlice(null, new float[]{Float.NaN, Float.POSITIVE_INFINITY, Float.NaN, 1});
            stack.addSlice(null, new float[]{2, 4, Float.NaN, 3});
            stack.addSlice(null, new float[]{4, 8, Float.NaN, 5});
            ImagePlus image = new ImagePlus("projection", stack);
            for (String operation : new String[]{"avg", "max", "min", "sum", "sd", "median"}) {
                ImagePlus result = ZProjector.run(image, operation);
                System.out.print(operation + "=");
                for (int x=0; x<4; x++) System.out.print(result.getProcessor().getf(x, 0) + " ");
                System.out.println();
            }
            return;
        }
        if (args[0].equals("rgbprojection")) {
            ImageStack stack = new ImageStack(2, 1);
            stack.addSlice(null, new ColorProcessor(2, 1, new int[]{0xff01020a, 0xff64c8fa}));
            stack.addSlice(null, new ColorProcessor(2, 1, new int[]{0xff02090b, 0xff321e0a}));
            ImagePlus source = new ImagePlus("rgb", stack);
            for (String operation : new String[]{"avg", "max", "min", "median", "sum", "sd"}) {
                ImagePlus result = ZProjector.run(source, operation);
                int a = result.getProcessor().getPixel(0, 0);
                int b = result.getProcessor().getPixel(1, 0);
                System.out.printf("%s: %06x,%06x%n", operation, a & 0xffffff, b & 0xffffff);
            }
            return;
        }
        if (args[0].equals("math")) {
            ShortProcessor shortImage = new ShortProcessor(3, 1, new short[]{1, 5, (short)65535}, null);
            shortImage.add(1.9);
            System.out.printf("add16=%.0f,%.0f,%.0f%n", shortImage.getf(0,0),shortImage.getf(1,0),shortImage.getf(2,0));
            shortImage = new ShortProcessor(3, 1, new short[]{1, 5, (short)65535}, null);
            shortImage.multiply(1.0/2.0);
            System.out.printf("divide16=%.0f,%.0f,%.0f%n", shortImage.getf(0,0),shortImage.getf(1,0),shortImage.getf(2,0));
            FloatProcessor floatImage = new FloatProcessor(1, 1, new float[]{0.1f});
            floatImage.add(0.2);
            System.out.printf("add32=%.17g%n", floatImage.getf(0,0));
            return;
        }
        if (args[0].equals("profile")) {
            byte[] values = new byte[12];
            for (int i = 0; i < values.length; i++) values[i] = (byte)i;
            ByteProcessor gray = new ByteProcessor(4, 3, values);
            gray.setInterpolate(false);
            System.out.println("gray=" + java.util.Arrays.toString(gray.getLine(0, 0, 3, 2)));
            ColorProcessor color = new ColorProcessor(2, 1, new int[]{0xff000000, 0xff010000});
            color.setInterpolate(false);
            System.out.println("rgb=" + java.util.Arrays.toString(color.getLine(0, 0, 1, 0)));
            return;
        }
        if (args[0].equals("projection")) {
            ImageStack stack = new ImageStack(2, 1);
            stack.addSlice(null, new short[]{1, (short)65535});
            stack.addSlice(null, new short[]{2, (short)50000});
            ImagePlus image = new ImagePlus("projection", stack);
            for (String operation : new String[]{"avg", "max", "min", "sum", "sd", "median"}) {
                ImagePlus result = ZProjector.run(image, operation);
                System.out.printf("%s: bitDepth=%d values=%.6f,%.6f%n", operation, result.getBitDepth(),
                    result.getProcessor().getf(0, 0), result.getProcessor().getf(1, 0));
            }
            return;
        }
        if (args[0].equals("binary")) {
            Prefs.padEdges = false;
            byte[] sample = {(byte)255,(byte)255,(byte)255,(byte)255,0,(byte)255,0,(byte)255,(byte)255,0,0,(byte)255,(byte)255,(byte)255,(byte)255,0};
            for (String operation : new String[] {"dilate", "erode", "open", "close"}) {
                ByteProcessor image = new ByteProcessor(4, 4, sample.clone());
                if (operation.equals("erode") || operation.equals("open")) image.erode(1, 0);
                if (operation.equals("dilate") || operation.equals("open") || operation.equals("close")) image.dilate(1, 0);
                if (operation.equals("close")) image.erode(1, 0);
                System.out.print(operation + "=");
                for (byte value : (byte[]) image.getPixels()) System.out.print((value & 255) == 0 ? "0" : "1");
                System.out.println();
            }
            return;
        }
        if (args[0].equals("verify")) {
            verify(IJ.openImage(folder.resolve("rust-stack.tif").toString()));
            System.out.println("Java ImageJ reopened Rust TIFF: all samples, 2 slices, 0.25 × 0.5 um/px");
            return;
        }
        ImageStack stack = new ImageStack(4, 3);
        for (int[] source : SLICES) {
            short[] slice = new short[source.length];
            for (int i = 0; i < slice.length; i++) slice[i] = (short) source[i];
            stack.addSlice("Reference", slice);
        }
        ImagePlus image = new ImagePlus("Reference", stack);
        Calibration scale = image.getCalibration();
        scale.pixelWidth = 0.25;
        scale.pixelHeight = 0.5;
        scale.setUnit("um");
        if (!new FileSaver(image).saveAsTiffStack(folder.resolve("java-stack.tif").toString())) {
            throw new IllegalStateException("Failed to create Java TIFF");
        }
        image.setRoi(new Roi(1, 0, 2, 2));
        ImageStatistics stats = image.getStatistics(Measurements.AREA | Measurements.MEAN
            | Measurements.STD_DEV | Measurements.MIN_MAX | Measurements.INTEGRATED_DENSITY);
        System.out.printf("ROI pixels=%d area=%.10f mean=%.10f sd=%.10f min=%.10f max=%.10f raw_sum=%.10f%n",
            stats.pixelCount, stats.area, stats.mean, stats.stdDev, stats.min, stats.max, stats.mean * stats.pixelCount);
        Line line = new Line(0, 0, 3, 2);
        image.setRoi(line);
        System.out.printf("Calibrated line length=%.10f%n", line.getLength());
        byte[] values = {0, 4, 4, 49, 99, 100, 101, (byte) 250};
        ByteProcessor byteImage = new ByteProcessor(4, 2, values);
        int bin = new AutoThresholder().getThreshold(AutoThresholder.Method.Otsu, byteImage.getHistogram());
        System.out.printf("Otsu split=%d, bright foreground starts at %d%n", bin, bin + 1);
    }

    private static final class CaptureParticles extends ij.plugin.filter.ParticleAnalyzer {
        final java.util.ArrayList<Roi> rois = new java.util.ArrayList<>();
        CaptureParticles(int options, ij.measure.ResultsTable table) { super(options, Measurements.AREA, table, 0, Double.POSITIVE_INFINITY); }
        @Override protected void saveResults(ImageStatistics stats, Roi roi) { super.saveResults(stats, roi); rois.add((Roi)roi.clone()); }
    }

    private static void verify(ImagePlus image) {
        if (image == null || image.getBitDepth() != 16 || image.getStackSize() != 2
            || image.getWidth() != 4 || image.getHeight() != 3) {
            throw new IllegalStateException("Unexpected Rust TIFF shape or bit depth");
        }
        Calibration scale = image.getCalibration();
        if (Math.abs(scale.pixelWidth - 0.25) > 1e-8 || Math.abs(scale.pixelHeight - 0.5) > 1e-8
            || !(scale.getUnit().equals("um") || scale.getUnit().equals("µm"))) {
            throw new IllegalStateException("Unexpected Rust calibration: " + scale);
        }
        for (int z = 0; z < SLICES.length; z++) {
            short[] pixels = (short[]) image.getStack().getPixels(z + 1);
            for (int i = 0; i < pixels.length; i++) {
                if (Short.toUnsignedInt(pixels[i]) != SLICES[z][i]) {
                    throw new IllegalStateException("Changed pixel at slice " + z + ", index " + i);
                }
            }
        }
    }
}
