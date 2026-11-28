M: MODULE
  NEWMODE P = STRUCT(a INT, b BOOL, s CHARS);
  NEWMODE Q = STRUCT(p P, tag CHARS);

  DCL x P;
  DCL y P;
  DCL q Q;
  DCL initial P INIT := [7, TRUE, "init"];

  Echo: PROC(v P) RETURNS(P);
    RETURN v;
  END Echo;

  x := [1, FALSE, "one"];
  ASSERT x.a = 1;
  ASSERT x.b = FALSE;
  ASSERT x.s = "one";
  y := Echo(x);
  ASSERT y.a = 1;
  ASSERT y.s = "one";
  y.s := "changed";
  ASSERT x.s = "one";
  q := [[2, TRUE, "two"], "outer"];
  ASSERT q.p.a = 2;
  ASSERT q.p.b = TRUE;
  ASSERT q.p.s = "two";
  ASSERT q.tag = "outer";
  ASSERT initial.a = 7;
  ASSERT initial.b = TRUE;
  ASSERT initial.s = "init";
END M;
