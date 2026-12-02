package dev.soletrando.android;

import android.content.Context;
import android.annotation.SuppressLint;
import android.content.res.ColorStateList;
import android.graphics.Canvas;
import android.graphics.Paint;
import android.graphics.Path;
import android.graphics.Typeface;
import android.graphics.drawable.GradientDrawable;
import android.graphics.drawable.RippleDrawable;
import android.view.Gravity;
import android.view.View;
import android.widget.LinearLayout;
import android.widget.TextView;

final class Ui {
    static final int CANVAS = 0xff070707;
    static final int SURFACE = 0xff0e0e0e;
    static final int RAISED = 0xff161616;
    static final int FIELD = 0xff1b1b1b;
    static final int BORDER = 0xff2b2b2b;
    static final int TEXT = 0xfff5f5f5;
    static final int MUTED = 0xffb5b5b5;
    static final int SUBTLE = 0xff929292;
    static final int INK = 0xff0d0d0d;
    static final int GREEN = 0xff8bb89d;
    static final int RED = 0xffcf9290;
    static final int AMBER = 0xffc9ae7c;
    private static Typeface inter;

    static int dp(Context context, float value) {
        return Math.round(value * context.getResources().getDisplayMetrics().density);
    }

    static Typeface type(Context context, int weight) {
        if (inter == null) inter = Typeface.createFromAsset(context.getAssets(), "InterVariable.ttf");
        return Typeface.create(inter, weight, false);
    }

    static TextView text(Context context, String label, int size, int color, int weight) {
        TextView view = new TextView(context);
        view.setText(label);
        view.setTextColor(color);
        view.setTextSize(size);
        view.setTypeface(type(context, weight));
        view.setLineSpacing(dp(context, 2), 1f);
        return view;
    }

    static GradientDrawable rounded(Context context, int color, int radius, int stroke) {
        GradientDrawable drawable = new GradientDrawable();
        drawable.setColor(color);
        drawable.setCornerRadius(dp(context, radius));
        if (stroke != 0) drawable.setStroke(dp(context, 1), stroke);
        return drawable;
    }

    static void buttonBackground(View view, int color, int radius, int stroke) {
        view.setBackground(new RippleDrawable(ColorStateList.valueOf(0x208bb89d),
                rounded(view.getContext(), color, radius, stroke), null));
    }

    static Mic floatingMic(Context context) {
        Mic mic = new Mic(context, INK, true);
        buttonBackground(mic, TEXT, 40, 0);
        return mic;
    }

    static TextView action(Context context, String label, boolean primary, Runnable run) {
        TextView view = text(context, label, 14, primary ? INK : TEXT, 600);
        view.setGravity(Gravity.CENTER);
        view.setMinHeight(dp(context, 48));
        view.setPadding(dp(context, 14), dp(context, 8), dp(context, 14), dp(context, 8));
        buttonBackground(view, primary ? TEXT : RAISED, 10, primary ? 0 : BORDER);
        view.setFocusable(true);
        view.setAccessibilityDelegate(new View.AccessibilityDelegate() {
            @Override public void onInitializeAccessibilityNodeInfo(View host,
                    android.view.accessibility.AccessibilityNodeInfo info) {
                super.onInitializeAccessibilityNodeInfo(host, info);
                info.setClassName("android.widget.Button");
            }
        });
        view.setOnClickListener(clicked -> run.run());
        return view;
    }

    static LinearLayout column(Context context) {
        LinearLayout view = new LinearLayout(context);
        view.setOrientation(LinearLayout.VERTICAL);
        return view;
    }

    static LinearLayout row(Context context) {
        LinearLayout view = new LinearLayout(context);
        view.setGravity(Gravity.CENTER_VERTICAL);
        return view;
    }

    static LinearLayout card(Context context) {
        LinearLayout card = column(context);
        card.setBackground(rounded(context, SURFACE, 12, BORDER));
        int inset = dp(context, 16);
        card.setPadding(inset, inset, inset, inset);
        return card;
    }

    static void add(LinearLayout column, View child, int gap) {
        LinearLayout.LayoutParams layout = new LinearLayout.LayoutParams(-1, -2);
        layout.topMargin = dp(column.getContext(), gap);
        column.addView(child, layout);
    }

    @SuppressLint("ViewConstructor") // Icons are created programmatically with their foreground color.
    static final class Mic extends View {
        private final Paint paint = new Paint(Paint.ANTI_ALIAS_FLAG);
        private final int color;
        private final boolean scalesWithButton;

        Mic(Context context, int color) {
            this(context, color, false);
        }

        private Mic(Context context, int color, boolean scalesWithButton) {
            super(context);
            this.color = color;
            this.scalesWithButton = scalesWithButton;
        }

        @Override protected void onDraw(Canvas canvas) {
            super.onDraw(canvas);
            int bounds = Math.min(getWidth(), getHeight());
            float size = scalesWithButton ? bounds * 24f / 56 : Math.min(dp(getContext(), 24), bounds);
            canvas.save();
            canvas.translate((getWidth() - size) / 2, (getHeight() - size) / 2);
            canvas.scale(size / 24, size / 24);
            paint.setColor(color);
            paint.setStyle(Paint.Style.STROKE);
            paint.setStrokeWidth(1.8f);
            paint.setStrokeCap(Paint.Cap.ROUND);
            canvas.drawRoundRect(8.5f, 2, 15.5f, 15, 3.5f, 3.5f, paint);
            canvas.drawArc(4.5f, 3.5f, 19.5f, 18.5f, 0, 180, false, paint);
            canvas.drawLine(12, 18.5f, 12, 22, paint);
            canvas.drawLine(8.5f, 22, 15.5f, 22, paint);
            canvas.restore();
        }
    }

    static final class Wave extends View {
        private final Paint paint = new Paint(Paint.ANTI_ALIAS_FLAG);
        private final Path contour = new Path();
        private final float[] levels = new float[24];

        Wave(Context context) {
            super(context);
            setImportantForAccessibility(IMPORTANT_FOR_ACCESSIBILITY_NO);
        }

        void update(float level) {
            System.arraycopy(levels, 1, levels, 0, levels.length - 1);
            levels[levels.length - 1] = level;
            invalidate();
        }

        @Override protected void onDraw(Canvas canvas) {
            super.onDraw(canvas);
            float mid = getHeight() / 2f;
            float step = getWidth() / (levels.length - 1f);
            contour.reset();
            contour.moveTo(0, mid);
            for (int i = 0; i < levels.length; i++) {
                contour.lineTo(i * step, mid - halfHeight(i, mid));
            }
            for (int i = levels.length - 1; i >= 0; i--) {
                contour.lineTo(i * step, mid + halfHeight(i, mid));
            }
            contour.close();
            paint.setColor(0x668bb89d);
            paint.setStyle(Paint.Style.FILL);
            canvas.drawPath(contour, paint);
            paint.setColor(GREEN);
            paint.setStrokeWidth(dp(getContext(), 1));
            canvas.drawLine(0, mid, getWidth(), mid, paint);
        }

        private float halfHeight(int index, float mid) {
            float window = (float) Math.sin(Math.PI * index / (levels.length - 1));
            return Math.max(.5f, mid * levels[index] * window);
        }
    }
}
