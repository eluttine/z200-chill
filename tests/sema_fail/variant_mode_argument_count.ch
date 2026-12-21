M: MODULE
  NEWMODE V = STRUCT(
    tag INT,
    CASE tag OF
      (1): a INT
    ESAC
  );
  DCL x INT;
  x := SIZE(V(1, 2));
END M;
