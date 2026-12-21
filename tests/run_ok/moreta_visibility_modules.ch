A: MODULE
  GRANT Base;
  NEWMODE Base = MODULE SPEC
    GRANT Public, PublicProc;
    DCL hidden INT;
    DCL Public INT;
    PublicProc: PROC () RETURNS (INT) END;
  END Base;
  NEWMODE Base = MODULE BODY
    DCL hidden INT INIT := 5;
    DCL Public INT INIT := 1;
    PublicProc: PROC () RETURNS (INT);
      RESULT hidden;
    END PublicProc;
  END Base;
END A;

B: MODULE
  SEIZE Base;
  NEWMODE Derived = MODULE BODY BASED_ON Base
    GetHidden: PROC () RETURNS (INT);
      RESULT SELF.hidden;
    END GetHidden;
  END Derived;
  DCL d Derived;
  ASSERT d.GetHidden() = 5;
  ASSERT d.PublicProc() = 5;
END B;
