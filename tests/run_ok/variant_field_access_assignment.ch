M: MODULE
  NEWMODE V = STRUCT(
    tag INT,
    CASE tag OF
      (1): a INT,
      (2): b LONG_INT, c INT,
      ELSE d CHAR
    ESAC
  );
  DCL v V;
  DCL x INT;
  DCL log INT INIT := 0;

  v.tag := 1;
  v.a := 42;
  ASSERT v.tag = 1;
  ASSERT v.a = 42;

  v.tag := 2;
  v.b := 10000000000;
  v.c := 7;
  ASSERT v.b = 10000000000 AND v.c = 7;

  BEGIN
    x := v.a;
  END
  ON (TAGFAIL):
    log := 1;
  END;
  ASSERT log = 1;

  BEGIN
    v.d := 'x';
  END
  ON (TAGFAIL):
    log := 2;
  END;
  ASSERT log = 2;

  v.tag := 3;
  v.d := 'Z';
  ASSERT v.d = 'Z';
  ASSERT SIZE(v) = 24;
  ASSERT SIZE(V(2)) = 24;
  ASSERT SIZE(V(3)) = 16;

  WRITELINE("variant fields ok");
END M;
